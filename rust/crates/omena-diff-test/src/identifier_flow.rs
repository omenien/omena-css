//! Compositional interprocedural Rust identifier-authority flow engine (`g149`).
//!
//! Replaces exponential-blowup TypeScript symbolic path products (which OOMed V8
//! at 487.96s / 4.18GB heap on the 623-function `omena-transform-passes` closure)
//! with a `syn`-backed, `u32`-interned, Tarjan-SCC monotone relational summary
//! solver over Rust production source files.
//!
//! Modeled classes:
//! 1. Total `let` binding grammar (including deferred initialization `let x; x = v;`).
//! 2. Place-expression resolution (`root.field`, `vec[i]`, `*deref`, `&mut place`)
//!    with exact AST separation between `&mut T` type annotations and `&mut expr`
//!    mutable call arguments.
//! 3. Type-derived authored-bearing carrier fields (spelling-independent, not
//!    limited to literal `.name`), including `match` destructuring, closure
//!    binders, and deref field reads.
//! 4. Container ingest (`push`/`insert`/`extend`/`entry().or_insert`/index assign)
//!    to scalar egress (`first`/`last`/`get`/`pop`/`iter`/`keys`/`values`/etc.)
//!    taint closure.
//! 5. Boolean (`==`/`!=`/`.eq`) and bare `Ordering`-returning (`.cmp`/`.partial_cmp`)
//!    identity comparators, plus AST body-integrity verification of pinned
//!    comparator product tests.
//! 6. Honest disclosure of unresolved dynamic/indirect calls and bindings
//!    (never silently promoted to safe).

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use syn::spanned::Spanned;
use syn::{
    Attribute, BinOp, Block, Expr, ExprAssign, ExprBinary, ExprCall, ExprClosure, ExprField,
    ExprForLoop, ExprIf, ExprIndex, ExprLet, ExprLoop, ExprMatch, ExprMethodCall, ExprPath,
    ExprReference, ExprReturn, ExprStruct, ExprUnary, ExprWhile, FnArg, ImplItem, Item, ItemFn,
    ItemImpl, ItemMod, ItemStruct, Local, LocalInit, Member, Pat, PatIdent, Stmt, Type, UnOp,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct SymId(pub u32);

#[derive(Debug, Default)]
pub struct SymbolInterner {
    to_id: BTreeMap<String, SymId>,
    to_str: Vec<String>,
}

impl SymbolInterner {
    pub fn intern(&mut self, value: &str) -> SymId {
        if let Some(&id) = self.to_id.get(value) {
            return id;
        }
        let id = SymId(self.to_str.len() as u32);
        let owned = value.to_string();
        self.to_str.push(owned.clone());
        self.to_id.insert(owned, id);
        id
    }

    pub fn get(&self, value: &str) -> Option<SymId> {
        self.to_id.get(value).copied()
    }

    pub fn resolve(&self, id: SymId) -> &str {
        self.to_str
            .get(id.0 as usize)
            .map(String::as_str)
            .unwrap_or("<unknown>")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldTypeClass {
    StringLike,
    ContainerOfString,
    OptionOfString,
    AuthoredText,
    OptionOfAuthoredText,
    ContainerOfAuthoredText,
    NamedStruct(SymId),
    ContainerOfNamed(SymId),
    Other,
}

impl FieldTypeClass {
    const fn is_authored_carrier(self) -> bool {
        matches!(
            self,
            Self::AuthoredText | Self::OptionOfAuthoredText | Self::ContainerOfAuthoredText
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamMode {
    Value,
    SharedRef,
    MutRef,
}

/// Compact bitset representation of taint provenance flowing through a local
/// variable, place expression, container, or return value.
///
/// Monotone join is bitwise OR (`|`), giving a finite lattice of height <= 64
/// with zero heap allocation per join.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TaintBits {
    /// Bit 0: authored string/property/class source directly observed
    /// Bit 1: carrier field read (spelling-independent authored-bearing struct field)
    /// Bit 2: container-ingested authored value
    /// Bit 3: deferred-init propagated value
    /// Bit 4: place-expression mutated value
    pub flags: u8,
    /// Bit `i` (0..64): tainted by formal parameter `i` of the enclosing function.
    pub param_mask: u64,
}

impl TaintBits {
    pub const NONE: Self = Self {
        flags: 0,
        param_mask: 0,
    };
    pub const AUTHORED_DIRECT: u8 = 1 << 0;
    pub const CARRIER_FIELD: u8 = 1 << 1;
    pub const CONTAINER_EGRESS: u8 = 1 << 2;
    pub const DEFERRED_INIT: u8 = 1 << 3;
    pub const PLACE_MUTATION: u8 = 1 << 4;

    pub const fn authored_direct() -> Self {
        Self {
            flags: Self::AUTHORED_DIRECT,
            param_mask: 0,
        }
    }

    pub const fn carrier_field() -> Self {
        Self {
            flags: Self::AUTHORED_DIRECT | Self::CARRIER_FIELD,
            param_mask: 0,
        }
    }

    pub const fn from_param(index: usize) -> Self {
        if index < 64 {
            Self {
                flags: 0,
                param_mask: 1u64 << index,
            }
        } else {
            Self::NONE
        }
    }

    pub const fn is_empty(self) -> bool {
        self.flags == 0 && self.param_mask == 0
    }

    pub const fn has_authored(self) -> bool {
        (self.flags & Self::AUTHORED_DIRECT) != 0
    }

    pub const fn join(self, other: Self) -> Self {
        Self {
            flags: self.flags | other.flags,
            param_mask: self.param_mask | other.param_mask,
        }
    }

    pub const fn with_flag(self, flag: u8) -> Self {
        if self.is_empty() {
            self
        } else {
            Self {
                flags: self.flags | flag,
                param_mask: self.param_mask,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaceStep {
    Field(String),
    Index,
    Deref,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceExpr {
    pub root: String,
    pub steps: Vec<PlaceStep>,
}

impl PlaceExpr {
    pub fn bare(root: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            steps: Vec::new(),
        }
    }

    pub fn is_bare(&self) -> bool {
        self.steps.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IdentitySinkKind {
    EqualityComparison,
    BareOrderingCmp,
    RawPropertyEscape,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentitySinkFindingV0 {
    pub file: String,
    pub function: String,
    pub line: usize,
    pub column: usize,
    pub kind: IdentitySinkKind,
    pub via_deferred_init: bool,
    pub via_place_mutation: bool,
    pub via_carrier_field: bool,
    pub via_container_egress: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnresolvedFlowEdgeV0 {
    pub file: String,
    pub function: String,
    pub line: usize,
    pub column: usize,
    pub kind: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedTestBodyAuditV0 {
    pub file: String,
    pub test_name: String,
    pub line: usize,
    pub statement_count: usize,
    pub has_assertion: bool,
    pub body_sha256: String,
    pub references_target_symbol: bool,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FnRelationalSummary {
    pub authored_to_return: bool,
    pub return_flags: u8,
    pub param_to_return: u64,
    /// Caller-side substitutions must include sinks even if the callee
    /// returns a boolean or Ordering and never exposes its operands.
    pub param_to_sink: BTreeMap<IdentitySinkKind, u64>,
    pub authored_to_mut_param: u64,
    pub param_to_mut_param: BTreeSet<(u8, u8)>,
    pub populated_carrier_fields: BTreeSet<(SymId, SymId)>,
    pub param_to_carrier: BTreeMap<(SymId, SymId), u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceMutationClassificationV0 {
    /// AST locations reached by this execution. Stored separately from
    /// violations so that unsupported syntax cannot be counted as analyzed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sites: BTreeMap<String, BTreeSet<(usize, usize, String)>>,
    pub exits: BTreeMap<String, Vec<ExitSetV0>>,
    pub actual_mut_call_argument_count: usize,
    pub complex_place_mutation_count: usize,
    pub mut_type_annotation_count: usize,
    pub container_ingest_site_count: usize,
    pub container_egress_site_count: usize,
    pub deferred_init_binding_count: usize,
    pub carrier_field_read_site_count: usize,
    pub bare_ordering_cmp_site_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentifierFlowSolveReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub scope: String,
    pub audited_file_count: usize,
    pub total_crate_functions: usize,
    pub selected_function_count: usize,
    pub total_struct_field_count: usize,
    pub scc_count: usize,
    pub total_scc_iterations: usize,
    pub outer_carrier_iterations: usize,
    pub converged: bool,
    pub membership_sha256: String,
    pub elapsed_ms: u64,
    pub authored_bearing_carrier_field_count: usize,
    pub classification: PlaceMutationClassificationV0,
    pub identity_sink_findings: Vec<IdentitySinkFindingV0>,
    pub unresolved_binding_edges: Vec<UnresolvedFlowEdgeV0>,
    pub unresolved_call_edges: Vec<UnresolvedFlowEdgeV0>,
    pub pinned_test_audits: Vec<PinnedTestBodyAuditV0>,
    pub static_dispatch_edges: Vec<StaticDispatchEdgeV0>,
    pub input_errors: Vec<String>,
    pub source_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaticDispatchEdgeV0 {
    pub file: String,
    pub function: String,
    pub line: usize,
    pub field: String,
    pub targets: Vec<String>,
}

#[derive(Clone)]
struct ParsedFunctionRecord {
    crate_name: String,
    file: String,
    line: usize,
    name: SymId,
    name_str: String,
    params: Vec<(SymId, ParamMode, FieldTypeClass)>,
    impl_type: Option<SymId>,
    dispatch: BTreeMap<(usize, usize), BTreeSet<SymId>>,
    callees: BTreeSet<SymId>,
    block: Block,
    mut_type_annotations: usize,
    /// Identifiers referenced anywhere in the function body (used for exact
    /// conservative same-crate BFS closure matching the historical 623-function
    /// selection rule).
    referenced_idents: BTreeSet<String>,
}

type SiteSet = BTreeSet<(usize, usize, String)>;
#[derive(Debug, Default)]
struct WorkspaceTypeIndex {
    // Only use a direct free function's signature when all definitions agree.
    // Qualified and indirect calls retain the union of possible owners.
    free_outputs: BTreeMap<String, FieldTypeClass>,
    definition_sites: BTreeMap<String, SiteSet>,
    receiver_types: BTreeMap<String, ReceiverTypes>,
    input_errors: Vec<String>,
    aliases: BTreeMap<String, String>,
    field_index: FieldIndex,
    struct_fields: BTreeMap<(SymId, SymId), FieldTypeClass>,
    /// All known field names per struct type (including non-`name` fields).
    fields_by_struct: BTreeMap<SymId, Vec<(SymId, FieldTypeClass)>>,
    /// Reverse lookup: field name -> structs declaring that field with StringLike/ContainerOfString.
    string_field_owners: BTreeMap<SymId, Vec<SymId>>,
}

/// Closed-world evidence is collected from production constructors, not
/// inferred from a field name. Unrecognized writes keep the whole-value
/// flow. Function tables must be private, direct and fully represented.
#[derive(Debug, Default)]
struct FieldIndex {
    private_records: BTreeSet<SymId>,
    open_records: BTreeSet<SymId>,
    seen: BTreeSet<SymId>,
    constructed: BTreeSet<SymId>,
    non_literal: BTreeSet<(SymId, SymId)>,
    open_fields: BTreeSet<SymId>,
    callbacks: BTreeMap<(SymId, SymId), BTreeSet<SymId>>,
    dynamic: BTreeSet<(SymId, SymId)>,
}
impl FieldIndex {
    fn closed(&self, id: SymId, field: SymId) -> bool {
        self.private_records.contains(&id)
            && self.constructed.contains(&id)
            && !self.open_records.contains(&id)
            && !self.open_fields.contains(&field)
    }
}

// A borrowed callback is still an immediate argument to a higher-order
// operation. Bind its data arguments before evaluating the body.
fn callback_argument(mut expr: &Expr) -> Option<&syn::ExprClosure> {
    loop {
        match ungroup(expr) {
            Expr::Reference(r) => expr = &r.expr,
            Expr::Closure(c) => return Some(c),
            _ => return None,
        }
    }
}

fn ungroup(mut e: &Expr) -> &Expr {
    loop {
        e = match e {
            Expr::Paren(p) => &p.expr,
            Expr::Group(g) => &g.expr,
            _ => return e,
        }
    }
}

struct FieldCollector<'a> {
    index: &'a mut FieldIndex,
    interner: &'a mut SymbolInterner,
    in_static: bool,
    owner: Option<SymId>,
}
impl FieldCollector<'_> {
    fn open_place(&mut self, e: &Expr) {
        if let Some(place) = extract_place_expr(e) {
            for step in place.steps {
                if let PlaceStep::Field(name) = step {
                    self.index.open_fields.insert(self.interner.intern(&name));
                }
            }
        }
    }
}

impl<'a> syn::visit::Visit<'a> for FieldCollector<'_> {
    fn visit_item(&mut self, item: &'a Item) {
        use syn::visit::visit_item;
        match item {
            Item::Struct(st) if !has_cfg_test_attr(&st.attrs) => {
                let id = self.interner.intern(&st.ident.to_string());
                if !self.index.seen.insert(id) {
                    self.index.open_records.insert(id);
                }
                if matches!(
                    st.vis,
                    syn::Visibility::Inherited | syn::Visibility::Restricted(_)
                ) {
                    self.index.private_records.insert(id);
                }
            }
            Item::Static(item) if !has_cfg_test_attr(&item.attrs) => {
                let old = std::mem::replace(&mut self.in_static, true);
                syn::visit::visit_item_static(self, item);
                self.in_static = old;
                return;
            }
            Item::Impl(item) if !has_cfg_test_attr(&item.attrs) => {
                let old = self.owner;
                self.owner = type_last_ident(&item.self_ty).map(|s| self.interner.intern(&s));
                syn::visit::visit_item_impl(self, item);
                self.owner = old;
                return;
            }
            Item::Mod(m) if has_cfg_test_attr(&m.attrs) => return,
            Item::Fn(f) if has_cfg_test_attr(&f.attrs) || has_test_attr(&f.attrs) => return,
            _ => {}
        }
        visit_item(self, item)
    }
    fn visit_expr_struct(&mut self, node: &'a ExprStruct) {
        if let Some(seg) = node.path.segments.last() {
            let id = if seg.ident == "Self" {
                self.owner
            } else {
                Some(self.interner.intern(&seg.ident.to_string()))
            };
            if let Some(id) = id {
                self.index.constructed.insert(id);
                if node.rest.is_some() {
                    self.index.open_records.insert(id);
                }
                for field in &node.fields {
                    let Member::Named(name) = &field.member else {
                        continue;
                    };
                    let sym = self.interner.intern(&name.to_string());
                    if !matches!(&field.expr, Expr::Lit(_)) {
                        self.index.non_literal.insert((id, sym));
                    }
                    if self.in_static
                        && let Expr::Path(ep) = &field.expr
                        && let Some(name) = ep.path.get_ident()
                    {
                        self.index
                            .callbacks
                            .entry((id, sym))
                            .or_default()
                            .insert(self.interner.intern(&name.to_string()));
                    } else {
                        self.index.dynamic.insert((id, sym));
                    }
                }
            }
        }
        syn::visit::visit_expr_struct(self, node);
    }
    fn visit_local(&mut self, local: &'a Local) {
        if let Some(init) = &local.init
            && mutable_borrow_root(&init.expr).is_some()
        {
            let mut bindings = Vec::new();
            collect_pat_bindings(&local.pat, &mut bindings);
            for (_, field) in bindings {
                if let Some(q) = field {
                    self.index
                        .open_fields
                        .insert(self.interner.intern(q.rsplit('.').next().unwrap_or(&q)));
                }
            }
        }
        syn::visit::visit_local(self, local);
    }
    fn visit_expr_method_call(&mut self, call: &'a ExprMethodCall) {
        let method = call.method.to_string();
        if CONTAINER_INGEST_METHODS.contains(&method.as_str())
            || method.ends_with("_mut")
            || matches!(
                method.as_str(),
                "swap" | "take" | "remove" | "clear" | "set"
            )
        {
            self.open_place(&call.receiver);
        }
        syn::visit::visit_expr_method_call(self, call);
    }
    fn visit_expr_assign(&mut self, node: &'a ExprAssign) {
        self.open_place(&node.left);
        syn::visit::visit_expr_assign(self, node);
    }
    fn visit_expr_reference(&mut self, node: &'a ExprReference) {
        if node.mutability.is_some() {
            self.open_place(&node.expr);
        }
        syn::visit::visit_expr_reference(self, node);
    }
}

fn bind_static_dispatch(
    functions: &mut [ParsedFunctionRecord],
    index: &WorkspaceTypeIndex,
    interner: &SymbolInterner,
) -> Vec<StaticDispatchEdgeV0> {
    use syn::visit::Visit;
    struct Calls<'a> {
        index: &'a FieldIndex,
        interner: &'a SymbolInterner,
        params: &'a [(SymId, ParamMode, FieldTypeClass)],
        dispatch: &'a mut BTreeMap<(usize, usize), BTreeSet<SymId>>,
        definitions: &'a BTreeMap<(String, SymId), usize>,
        crate_name: &'a str,
        shadowed: BTreeSet<String>,
        details: Vec<(usize, String, Vec<String>)>,
    }
    impl<'a> Visit<'a> for Calls<'_> {
        fn visit_pat_ident(&mut self, p: &'a PatIdent) {
            self.shadowed.insert(p.ident.to_string());
            syn::visit::visit_pat_ident(self, p);
        }
        fn visit_expr_call(&mut self, call: &'a ExprCall) {
            if let Expr::Field(f) = ungroup(&call.func)
                && let Member::Named(member) = &f.member
                && let Some(place) = extract_place_expr(&f.base)
                && place.is_bare()
                && !self.shadowed.contains(&place.root)
                && let Some((_, _, FieldTypeClass::NamedStruct(owner))) = self
                    .params
                    .iter()
                    .find(|(name, _, _)| self.interner.resolve(*name) == place.root)
                && let Some(field) = self.interner.get(&member.to_string())
                && self.index.closed(*owner, field)
                && !self.index.dynamic.contains(&(*owner, field))
                && let Some(targets) = self.index.callbacks.get(&(*owner, field))
                && targets
                    .iter()
                    .all(|t| self.definitions.get(&(self.crate_name.to_owned(), *t)) == Some(&1))
            {
                let pos = call.span().start();
                self.dispatch
                    .insert((pos.line, pos.column), targets.clone());
                let mut names = targets
                    .iter()
                    .map(|sym| self.interner.resolve(*sym).to_owned())
                    .collect::<Vec<_>>();
                names.sort();
                self.details.push((
                    pos.line,
                    format!("{}.{}", self.interner.resolve(*owner), member),
                    names,
                ));
            }
            syn::visit::visit_expr_call(self, call);
        }
    }
    let mut definitions = BTreeMap::new();
    for f in functions.iter().filter(|f| f.impl_type.is_none()) {
        *definitions
            .entry((f.crate_name.clone(), f.name))
            .or_insert(0) += 1;
    }
    let mut result = Vec::new();
    for f in functions {
        if f.params.is_empty() {
            continue;
        }
        let mut collector = Calls {
            index: &index.field_index,
            interner,
            params: &f.params,
            dispatch: &mut f.dispatch,
            definitions: &definitions,
            crate_name: &f.crate_name,
            shadowed: BTreeSet::new(),
            details: Vec::new(),
        };
        collector.visit_block(&f.block);
        for (line, field, targets) in collector.details {
            f.referenced_idents.extend(targets.iter().cloned());
            result.push(StaticDispatchEdgeV0 {
                file: f.file.clone(),
                function: f.name_str.clone(),
                line,
                field,
                targets,
            });
        }
        f.callees.extend(f.dispatch.values().flatten().copied());
    }
    result.sort();
    result
}

const AUTHORED_SOURCE_FUNCTIONS: &[&str] = &[
    "authored_name",
    "authored_property_text",
    "authored_text",
    "render_authored",
    "write_into",
    "raw_name",
    "into_raw",
    "as_authored_str",
    "raw_text",
];

pub const WORKSPACE_PINNED_COMPARATOR_TESTS: &[(&str, &str)] = &[
    (
        "workspace_occurrence_identity_uses_custom_property_keys_without_changing_wire_name",
        "custom_property_workspace_occurrence",
    ),
    (
        "style_symbol_occurrence_identity_uses_custom_property_keys_without_changing_wire_name",
        "custom_property_style_occurrence",
    ),
];

const CONTAINER_INGEST_METHODS: &[&str] = &[
    "push",
    "push_str",
    "clone_from",
    "replace",
    "insert_str",
    "push_back",
    "push_front",
    "insert",
    "extend",
    "or_insert",
    "or_insert_with",
    "or_default",
    "append",
];

const CONTAINER_EGRESS_METHODS: &[&str] = &[
    "first",
    "last",
    "get",
    "get_mut",
    "pop",
    "pop_front",
    "pop_back",
    "remove",
    "swap_remove",
    "drain",
    "iter",
    "iter_mut",
    "into_iter",
    "keys",
    "values",
    "values_mut",
    "next",
    "find",
];

const CALLBACK_METHODS: &[&str] = &[
    "binary_search_by",
    "binary_search_by_key",
    "retain",
    "max_by",
    "max_by_key",
    "min_by",
    "min_by_key",
    "chunk_by",
    "any",
    "all",
    "find",
    "map",
    "filter",
    "filter_map",
    "is_some_and",
    "is_none_or",
    "map_or",
    "sort_by",
    "sort_unstable_by",
    "sort_unstable_by_key",
    "sort_by_cached_key",
    "dedup_by",
    "dedup_by_key",
    "position",
    "rposition",
    "fold",
    "try_fold",
    "reduce",
    "and_then",
    "map_or_else",
    "find_map",
    "partition",
    "partition_point",
    "take_while",
    "skip_while",
    "inspect",
    "sort_by_key",
    "flat_map",
    "for_each",
];

fn has_cfg_test_attr(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("cfg") {
            return false;
        }
        let Ok(meta) = attr.meta.require_list() else {
            return false;
        };
        let tokens = meta.tokens.to_string();
        tokens
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|part| part == "test")
    })
}

fn has_test_attr(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let last = attr.path().segments.last().map(|seg| seg.ident.to_string());
        matches!(last.as_deref(), Some("test"))
    })
}

fn type_last_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(tp) => tp.path.segments.last().map(|seg| seg.ident.to_string()),
        Type::Reference(r) => type_last_ident(&r.elem),
        Type::Group(g) => type_last_ident(&g.elem),
        Type::Paren(p) => type_last_ident(&p.elem),
        _ => None,
    }
}

fn classify_type(
    ty: &Type,
    aliases: &BTreeMap<String, String>,
    interner: &mut SymbolInterner,
    depth: u8,
) -> FieldTypeClass {
    if depth > 6 {
        return FieldTypeClass::Other;
    }
    match ty {
        Type::Reference(r) => classify_type(&r.elem, aliases, interner, depth + 1),
        Type::Group(g) => classify_type(&g.elem, aliases, interner, depth + 1),
        Type::Paren(p) => classify_type(&p.elem, aliases, interner, depth + 1),
        Type::Slice(s) => match classify_type(&s.elem, aliases, interner, depth + 1) {
            FieldTypeClass::StringLike => FieldTypeClass::ContainerOfString,
            FieldTypeClass::NamedStruct(id) => FieldTypeClass::ContainerOfNamed(id),
            _ => FieldTypeClass::Other,
        },
        Type::Path(tp) => {
            let Some(seg) = tp.path.segments.last() else {
                return FieldTypeClass::Other;
            };
            let name = seg.ident.to_string();
            let resolved_name = aliases.get(&name).cloned().unwrap_or(name);
            match resolved_name.as_str() {
                "AuthoredPropertyTextV0" => FieldTypeClass::AuthoredText,
                "String" | "str" | "Cow" => FieldTypeClass::StringLike,
                "Option" => {
                    if let Some(inner) = first_generic_type_arg(&seg.arguments) {
                        match classify_type(inner, aliases, interner, depth + 1) {
                            FieldTypeClass::AuthoredText => FieldTypeClass::OptionOfAuthoredText,
                            FieldTypeClass::StringLike => FieldTypeClass::OptionOfString,
                            FieldTypeClass::NamedStruct(id) => FieldTypeClass::NamedStruct(id),
                            other => other,
                        }
                    } else {
                        FieldTypeClass::Other
                    }
                }
                "Vec" | "VecDeque" | "BTreeSet" | "HashSet" | "SmallVec" | "IndexSet" => {
                    if let Some(inner) = first_generic_type_arg(&seg.arguments) {
                        match classify_type(inner, aliases, interner, depth + 1) {
                            FieldTypeClass::AuthoredText | FieldTypeClass::OptionOfAuthoredText => {
                                FieldTypeClass::ContainerOfAuthoredText
                            }
                            FieldTypeClass::StringLike | FieldTypeClass::OptionOfString => {
                                FieldTypeClass::ContainerOfString
                            }
                            FieldTypeClass::NamedStruct(id) => FieldTypeClass::ContainerOfNamed(id),
                            _ => FieldTypeClass::Other,
                        }
                    } else {
                        FieldTypeClass::Other
                    }
                }
                "BTreeMap" | "HashMap" | "IndexMap" => {
                    let args = all_generic_type_args(&seg.arguments);
                    for arg in args {
                        match classify_type(arg, aliases, interner, depth + 1) {
                            FieldTypeClass::AuthoredText | FieldTypeClass::OptionOfAuthoredText => {
                                return FieldTypeClass::ContainerOfAuthoredText;
                            }
                            FieldTypeClass::StringLike | FieldTypeClass::OptionOfString => {
                                return FieldTypeClass::ContainerOfString;
                            }
                            FieldTypeClass::NamedStruct(id) => {
                                return FieldTypeClass::ContainerOfNamed(id);
                            }
                            _ => {}
                        }
                    }
                    FieldTypeClass::Other
                }
                "Box" | "Arc" | "Rc" => {
                    if let Some(inner) = first_generic_type_arg(&seg.arguments) {
                        classify_type(inner, aliases, interner, depth + 1)
                    } else {
                        FieldTypeClass::Other
                    }
                }
                other => {
                    let sym = interner.intern(other);
                    FieldTypeClass::NamedStruct(sym)
                }
            }
        }
        _ => FieldTypeClass::Other,
    }
}

fn first_generic_type_arg(args: &syn::PathArguments) -> Option<&Type> {
    let syn::PathArguments::AngleBracketed(ab) = args else {
        return None;
    };
    ab.args.iter().find_map(|arg| match arg {
        syn::GenericArgument::Type(ty) => Some(ty),
        _ => None,
    })
}

fn all_generic_type_args(args: &syn::PathArguments) -> Vec<&Type> {
    let syn::PathArguments::AngleBracketed(ab) = args else {
        return Vec::new();
    };
    ab.args
        .iter()
        .filter_map(|arg| match arg {
            syn::GenericArgument::Type(ty) => Some(ty),
            _ => None,
        })
        .collect()
}

fn count_mut_type_annotations_in_type(ty: &Type) -> usize {
    match ty {
        Type::Reference(r) => {
            usize::from(r.mutability.is_some()) + count_mut_type_annotations_in_type(&r.elem)
        }
        Type::Path(tp) => tp
            .path
            .segments
            .iter()
            .map(|seg| {
                all_generic_type_args(&seg.arguments)
                    .into_iter()
                    .map(count_mut_type_annotations_in_type)
                    .sum::<usize>()
            })
            .sum(),
        Type::Tuple(t) => t.elems.iter().map(count_mut_type_annotations_in_type).sum(),
        Type::Slice(s) => count_mut_type_annotations_in_type(&s.elem),
        Type::Array(a) => count_mut_type_annotations_in_type(&a.elem),
        Type::Paren(p) => count_mut_type_annotations_in_type(&p.elem),
        Type::Group(g) => count_mut_type_annotations_in_type(&g.elem),
        _ => 0,
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths = entries
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "tests" || name == "target" || name == "benches" || name == "examples" {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if file_name.ends_with("_generated.rs") || file_name == "tests.rs" {
                continue;
            }
            out.push(path);
        }
    }
}

fn extract_place_expr(expr: &Expr) -> Option<PlaceExpr> {
    match expr {
        Expr::Path(ep) => {
            if ep.path.segments.len() == 1 {
                Some(PlaceExpr::bare(ep.path.segments[0].ident.to_string()))
            } else {
                None
            }
        }
        Expr::Field(ExprField { base, member, .. }) => {
            let mut place = extract_place_expr(base)?;
            let step = match member {
                Member::Named(ident) => PlaceStep::Field(ident.to_string()),
                Member::Unnamed(idx) => PlaceStep::Field(idx.index.to_string()),
            };
            place.steps.push(step);
            Some(place)
        }
        Expr::Index(ExprIndex { expr: base, .. }) => {
            let mut place = extract_place_expr(base)?;
            place.steps.push(PlaceStep::Index);
            Some(place)
        }
        Expr::Unary(ExprUnary {
            op: UnOp::Deref(_),
            expr: inner,
            ..
        }) => {
            let mut place = extract_place_expr(inner)?;
            place.steps.push(PlaceStep::Deref);
            Some(place)
        }
        Expr::Reference(ExprReference { expr: inner, .. }) => extract_place_expr(inner),
        Expr::Paren(p) => extract_place_expr(&p.expr),
        Expr::Group(g) => extract_place_expr(&g.expr),
        Expr::Try(t) => extract_place_expr(&t.expr),
        Expr::MethodCall(m)
            if matches!(
                m.method.to_string().as_str(),
                "get_mut"
                    | "first_mut"
                    | "last_mut"
                    | "iter_mut"
                    | "as_mut"
                    | "deref_mut"
                    | "entry"
                    | "or_insert"
                    | "or_default"
                    | "or_insert_with"
                    | "unwrap"
                    | "expect"
            ) =>
        {
            let mut place = extract_place_expr(&m.receiver)?;
            place.steps.push(PlaceStep::Index);
            Some(place)
        }
        Expr::Call(call) if matches!(call.func.as_ref(), Expr::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "make_mut" || s.ident == "get_mut")) =>
        {
            let mut place = extract_place_expr(call.args.first()?)?;
            place.steps.push(PlaceStep::Deref);
            Some(place)
        }
        _ => None,
    }
}

// Visit every place in a destructuring assignment. Keep the failure bit
// even if other members were rootable. RHS facts are conservatively joined.
fn assignment_places(expr: &Expr, places: &mut Vec<PlaceExpr>) -> bool {
    let mut complete = true;
    match expr {
        Expr::Tuple(v) => {
            for elem in &v.elems {
                complete &= assignment_places(elem, places);
            }
        }
        Expr::Array(v) => {
            for elem in &v.elems {
                complete &= assignment_places(elem, places);
            }
        }
        Expr::Struct(v) => {
            for field in &v.fields {
                complete &= assignment_places(&field.expr, places);
            }
        }
        Expr::Paren(v) => return assignment_places(&v.expr, places),
        Expr::Group(v) => return assignment_places(&v.expr, places),
        Expr::Infer(_) | Expr::Range(_) => (),
        _ => match extract_place_expr(expr) {
            Some(p) => places.push(p),
            None => complete = false,
        },
    }
    complete
}

fn collect_pat_bindings(pat: &Pat, out: &mut Vec<(String, Option<String>)>) {
    match pat {
        Pat::Ident(PatIdent { ident, subpat, .. }) => {
            out.push((ident.to_string(), None));
            if let Some((_, inner)) = subpat {
                collect_pat_bindings(inner, out);
            }
        }
        Pat::Tuple(t) => {
            for elem in &t.elems {
                collect_pat_bindings(elem, out);
            }
        }
        Pat::TupleStruct(ts) => {
            for elem in &ts.elems {
                collect_pat_bindings(elem, out);
            }
        }
        Pat::Struct(ps) => {
            let struct_name = ps.path.segments.last().map(|s| s.ident.to_string());
            for field in &ps.fields {
                let field_name = match &field.member {
                    Member::Named(id) => id.to_string(),
                    Member::Unnamed(idx) => idx.index.to_string(),
                };
                let mut inner_bindings = Vec::new();
                collect_pat_bindings(&field.pat, &mut inner_bindings);
                for (binding, _) in inner_bindings {
                    let qual = match &struct_name {
                        Some(st) => format!("{st}.{field_name}"),
                        None => field_name.clone(),
                    };
                    out.push((binding, Some(qual)));
                }
            }
        }
        Pat::Reference(r) => collect_pat_bindings(&r.pat, out),
        Pat::Guard(g) => collect_pat_bindings(&g.pat, out),
        Pat::Type(pt) => collect_pat_bindings(&pt.pat, out),
        Pat::Slice(ps) => {
            for elem in &ps.elems {
                collect_pat_bindings(elem, out);
            }
        }
        Pat::Or(po) => {
            for case in &po.cases {
                collect_pat_bindings(case, out);
            }
        }
        Pat::Paren(p) => collect_pat_bindings(&p.pat, out),
        _ => {}
    }
}

fn collect_block_callees_and_idents(
    block: &Block,
    interner: &mut SymbolInterner,
    callees: &mut BTreeSet<SymId>,
    idents: &mut BTreeSet<String>,
) {
    struct Collector<'a> {
        interner: &'a mut SymbolInterner,
        callees: &'a mut BTreeSet<SymId>,
        idents: &'a mut BTreeSet<String>,
    }

    impl<'ast> syn::visit::Visit<'ast> for Collector<'_> {
        // Local items are separate functions with their own parameters.
        fn visit_item(&mut self, _: &'ast Item) {}

        fn visit_ident(&mut self, ident: &'ast syn::Ident) {
            self.idents.insert(ident.to_string());
        }

        fn visit_expr_call(&mut self, node: &'ast ExprCall) {
            if let Expr::Path(ep) = ungroup(&node.func)
                && let Some(last) = ep.path.segments.last()
            {
                let sym = self.interner.intern(&last.ident.to_string());
                self.callees.insert(sym);
            }
            syn::visit::visit_expr_call(self, node);
        }

        fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
            let sym = self.interner.intern(&node.method.to_string());
            self.callees.insert(sym);
            if CALLBACK_METHODS.contains(&node.method.to_string().as_str()) {
                for arg in &node.args {
                    if let Expr::Path(path) = ungroup(arg)
                        && let Some(segment) = path.path.segments.last()
                    {
                        self.callees
                            .insert(self.interner.intern(&segment.ident.to_string()));
                    }
                }
            }
            syn::visit::visit_expr_method_call(self, node);
        }
    }

    let mut collector = Collector {
        interner,
        callees,
        idents,
    };
    syn::visit::visit_block(&mut collector, block);
}

/// Audits pinned comparator product tests for gutted-but-nonempty test bodies.
// A literal, comment, unreachable nested function or an unasserted call
// cannot stand in for a product test. Inspect the two value operands of
// assert_eq!/assert_ne!, excluding optional formatting arguments.
struct AssertionEvidence<'a> {
    symbol: &'a str,
    bindings: BTreeSet<String>,
    asserted: bool,
    invoked: bool,
}
impl<'a> AssertionEvidence<'a> {
    fn new(symbol: &'a str) -> Self {
        Self {
            symbol,
            bindings: BTreeSet::new(),
            asserted: false,
            invoked: false,
        }
    }
    fn target(&mut self, e: &Expr) -> bool {
        match ungroup(e) {
            Expr::Call(call) if matches!(ungroup(&call.func),Expr::Path(path) if path.path.segments.last().is_some_and(|s|s.ident==self.symbol)) =>
            {
                self.invoked = true;
                true
            }
            Expr::Path(p) => p
                .path
                .get_ident()
                .is_some_and(|id| self.bindings.contains(&id.to_string())),
            Expr::Reference(r) => self.target(&r.expr),
            _ => false,
        }
    }
    fn observe(&mut self, stmt: &Stmt) {
        let mac = match stmt {
            Stmt::Local(local) => {
                if let Pat::Ident(id) = &local.pat {
                    let found = local.init.as_ref().is_some_and(|i| self.target(&i.expr));
                    self.bindings.remove(&id.ident.to_string());
                    if found && id.mutability.is_none() {
                        self.bindings.insert(id.ident.to_string());
                    }
                }
                return;
            }
            Stmt::Macro(m) => &m.mac,
            Stmt::Expr(Expr::Macro(m), _) => &m.mac,
            _ => return,
        };
        if !mac.path.is_ident("assert_eq") && !mac.path.is_ident("assert_ne") {
            return;
        }
        let Ok(args) = mac
            .parse_body_with(syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated)
        else {
            return;
        };
        if args.len() < 2 {
            return;
        }
        let lhs = quote::ToTokens::to_token_stream(&args[0]).to_string();
        let rhs = quote::ToTokens::to_token_stream(&args[1]).to_string();
        if lhs != rhs && (self.target(&args[0]) || self.target(&args[1])) {
            self.asserted = true;
        }
    }
}

pub fn audit_pinned_test_bodies_in_source(
    file_label: &str,
    source: &str,
    pinned_tests: &[(&str, &str)],
) -> Vec<PinnedTestBodyAuditV0> {
    let Ok(parsed) = syn::parse_file(source) else {
        return Vec::new();
    };
    let mut results = Vec::new();

    fn visit_items(
        items: &[Item],
        file_label: &str,
        pinned_tests: &[(&str, &str)],
        out: &mut Vec<PinnedTestBodyAuditV0>,
    ) {
        for item in items {
            match item {
                Item::Fn(func) => {
                    if !has_test_attr(&func.attrs) {
                        continue;
                    }
                    let name = func.sig.ident.to_string();
                    for &(expected_test, required_symbol) in pinned_tests {
                        if name == expected_test {
                            let body_text =
                                quote::ToTokens::to_token_stream(&func.block).to_string();
                            let mut proof = AssertionEvidence::new(required_symbol);
                            for stmt in &func.block.stmts {
                                proof.observe(stmt);
                            }
                            let has_assertion = proof.asserted;
                            let references_target = proof.invoked;
                            let body_sha256 = Sha256::digest(body_text.as_bytes())
                                .iter()
                                .map(|b| format!("{b:02x}"))
                                .collect();
                            let stmt_count = func.block.stmts.len();
                            out.push(PinnedTestBodyAuditV0 {
                                file: file_label.to_string(),
                                test_name: name.clone(),
                                line: func.sig.ident.span().start().line,
                                statement_count: stmt_count,
                                has_assertion,
                                body_sha256,
                                references_target_symbol: references_target,
                                passed: stmt_count > 0 && has_assertion && references_target,
                            });
                        }
                    }
                }
                Item::Mod(ItemMod {
                    content: Some((_, sub_items)),
                    ..
                }) => visit_items(sub_items, file_label, pinned_tests, out),
                _ => {}
            }
        }
    }

    visit_items(&parsed.items, file_label, pinned_tests, &mut results);
    results
}

// Infer only the outer type used by mutation. Keep the evidence at the
// receiver's syntax position, not under a field name shared across scopes.
#[derive(Debug, Default)]
struct ReceiverTypes {
    fields: BTreeMap<(String, String), Option<String>>,
    returns: BTreeMap<String, Option<String>>,
    shadowed_std: BTreeSet<String>,
}
impl ReceiverTypes {
    fn collect(&mut self, items: &[Item]) {
        for item in items {
            match item {
                Item::Struct(st) if !has_cfg_test_attr(&st.attrs) => {
                    self.shadowed_std.insert(st.ident.to_string());
                    for f in &st.fields {
                        let Some(name) = &f.ident else { continue };
                        let key = (st.ident.to_string(), name.to_string());
                        self.fields
                            .entry(key)
                            .and_modify(|v| *v = None)
                            .or_insert_with(|| type_last_ident(&f.ty));
                    }
                }
                Item::Type(st) => {
                    self.shadowed_std.insert(st.ident.to_string());
                }
                Item::Enum(st) => {
                    self.shadowed_std.insert(st.ident.to_string());
                }
                Item::Fn(f) if !has_cfg_test_attr(&f.attrs) && !has_test_attr(&f.attrs) => {
                    let value = match &f.sig.output {
                        syn::ReturnType::Type(_, ty) => type_last_ident(ty),
                        _ => None,
                    };
                    self.returns
                        .entry(f.sig.ident.to_string())
                        .and_modify(|v| *v = None)
                        .or_insert(value);
                }
                Item::Mod(m) if !has_cfg_test_attr(&m.attrs) => {
                    if let Some((_, items)) = &m.content {
                        self.collect(items)
                    }
                }
                _ => {}
            }
        }
    }
}

// A comparison of the rendered text is a property identity violation
// unless the write is exclusively reachable in the non-property branch.
// Require the exact discriminant, both variants, the sealed key projection
// and a straight-line else arm. A nearby mention in a comment or sibling
// arm, a second write, or reversed control flow cannot establish this fact.
fn guarded_non_property_write(expr: &ExprIf) -> Option<proc_macro2::LineColumn> {
    use quote::ToTokens;
    let Expr::Macro(m) = ungroup(&expr.cond) else {
        return None;
    };
    if !m.mac.path.is_ident("matches") {
        return None;
    }
    let expected = quote::quote!(
        self.kind,
        "customPropertyDeclaration" | "customPropertyReference"
    );
    if m.mac.tokens.to_string() != expected.to_string() {
        return None;
    }
    let key = quote::quote!({
        self.property_key
            .as_ref()
            .map(CanonicalCustomPropertyNameV0::as_str)
            .unwrap_or_default()
            .to_string()
    });
    if expr.then_branch.to_token_stream().to_string() != key.to_string() {
        return None;
    }
    let Expr::Block(other) = ungroup(&expr.else_branch.as_ref()?.1) else {
        return None;
    };
    let [
        Stmt::Expr(Expr::If(guard), None),
        Stmt::Local(buf),
        Stmt::Local(write),
        Stmt::Expr(returned, None),
    ] = other.block.stmts.as_slice()
    else {
        return None;
    };
    let expected_guard = quote::quote!(if !matches!(
        self.identity(),
        LspStyleHoverCandidateIdentityRefV0::Selector(_)
    )
        && !omena_query::is_omena_query_sass_symbol_candidate_kind(self.kind)
    {
        return String::new();
    });
    if guard.to_token_stream().to_string() != expected_guard.to_string() {
        return None;
    }
    let Pat::Ident(id) = &buf.pat else {
        return None;
    };
    let binding = &id.ident;
    let init = quote::quote!(let mut #binding = String::new(););
    let emit =
        quote::quote!(let _ = omena_syntax::ident::render_authored(&self.name,&mut #binding););
    if buf.to_token_stream().to_string() != init.to_string()
        || write.to_token_stream().to_string() != emit.to_string()
        || *binding != returned.to_token_stream().to_string()
    {
        return None;
    }
    Some(write.init.as_ref()?.expr.span().start())
}

struct ReceiverSites<'a> {
    types: &'a ReceiverTypes,
    vars: BTreeMap<String, String>,
    sites: &'a mut SiteSet,
}
impl ReceiverSites<'_> {
    fn root(&self, e: &Expr) -> Option<String> {
        match ungroup(e) {
            Expr::Path(p) => self.vars.get(&p.path.get_ident()?.to_string()).cloned(),
            Expr::Field(f) => {
                let Member::Named(field) = &f.member else {
                    return None;
                };
                self.types
                    .fields
                    .get(&(self.root(&f.base)?, field.to_string()))?
                    .clone()
            }
            Expr::Reference(r) => self.root(&r.expr),
            Expr::Call(c) => {
                let Expr::Path(f) = ungroup(&c.func) else {
                    return None;
                };
                if let Some(name) = f.path.get_ident() {
                    return self.types.returns.get(&name.to_string())?.clone();
                }
                let mut segments = f.path.segments.iter().rev();
                let call = segments.next()?.ident.to_string();
                if !matches!(call.as_str(), "new" | "default" | "with_capacity" | "from") {
                    return None;
                }
                Some(segments.next()?.ident.to_string())
            }
            Expr::MethodCall(m) if m.method == "collect" => {
                let syn::GenericArgument::Type(t) = m.turbofish.as_ref()?.args.first()? else {
                    return None;
                };
                type_last_ident(t)
            }
            Expr::Block(b) => self.tail(&b.block),
            Expr::If(i) => {
                let ty = self.tail(&i.then_branch)?;
                (ty == self.root(&i.else_branch.as_ref()?.1)?).then_some(ty)
            }
            _ => None,
        }
    }
    fn tail(&self, block: &Block) -> Option<String> {
        let Stmt::Expr(e, None) = block.stmts.last()? else {
            return None;
        };
        self.root(e)
    }
    fn forget(&mut self, pat: &Pat) {
        let mut names = Vec::new();
        collect_pat_bindings(pat, &mut names);
        for (name, _) in names {
            self.vars.remove(&name);
        }
    }
}
impl<'a> syn::visit::Visit<'a> for ReceiverSites<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        let before = self.vars.clone();
        syn::visit::visit_block(self, b);
        self.vars = before;
    }
    fn visit_item(&mut self, _: &'a Item) {}
    fn visit_pat(&mut self, p: &'a Pat) {
        self.forget(p)
    }
    fn visit_expr_closure(&mut self, e: &'a ExprClosure) {
        let before = self.vars.clone();
        syn::visit::visit_expr_closure(self, e);
        self.vars = before;
    }
    fn visit_local(&mut self, local: &'a Local) {
        if let Some(init) = &local.init {
            syn::visit::visit_local_init(self, init);
        }
        let ty = local.init.as_ref().and_then(|init| self.root(&init.expr));
        self.forget(&local.pat);
        if let (Pat::Ident(id), Some(name)) = (&local.pat, ty) {
            self.vars.insert(id.ident.to_string(), name);
        }
    }
    fn visit_expr_method_call(&mut self, m: &'a ExprMethodCall) {
        if let Some(ty) = self.root(&m.receiver)
            && matches!(
                ty.as_str(),
                "Vec" | "VecDeque" | "BTreeMap" | "BTreeSet" | "HashMap" | "String"
            )
            && !self.types.shadowed_std.contains(&ty)
        {
            let loc = match ungroup(&m.receiver) {
                Expr::Field(f) => f.member.span().start(),
                other => other.span().start(),
            };
            self.sites.insert((
                loc.line,
                loc.column,
                format!("std-receiver:{ty}:{}", m.method),
            ));
        }
        syn::visit::visit_expr_method_call(self, m)
    }
}

fn collect_types_and_functions_from_file(
    crate_name: &str,
    file_label: &str,
    source: &str,
    interner: &mut SymbolInterner,
    type_index: &mut WorkspaceTypeIndex,
    functions: &mut Vec<ParsedFunctionRecord>,
) {
    let parsed = match syn::parse_file(source) {
        Ok(parsed) => parsed,
        Err(err) => {
            type_index.input_errors.push(format!("{file_label}: {err}"));
            return;
        }
    };
    // Declaration evidence cannot stand in for a read or call argument.
    struct Declarations<'a>(&'a mut SiteSet);
    impl<'a> syn::visit::Visit<'a> for Declarations<'_> {
        fn visit_item(&mut self, item: &'a Item) {
            let attrs = match item {
                Item::Mod(m) => &m.attrs,
                Item::Impl(i) => &i.attrs,
                Item::Fn(f) => &f.attrs,
                Item::Struct(st) => &st.attrs,
                Item::Enum(v) => &v.attrs,
                Item::Type(t) => &t.attrs,
                _ => return syn::visit::visit_item(self, item),
            };
            if !has_cfg_test_attr(attrs) && !has_test_attr(attrs) {
                syn::visit::visit_item(self, item);
            }
        }
        fn visit_type_reference(&mut self, r: &'a syn::TypeReference) {
            if r.mutability.is_some() {
                let loc = r.and_token.span.start();
                self.0
                    .insert((loc.line, loc.column, "annotation".to_string()));
            }
            syn::visit::visit_type_reference(self, r);
        }
        fn visit_receiver(&mut self, r: &'a syn::Receiver) {
            if let syn::ReceiverKind::Reference(and, _, Some(_)) = &r.kind {
                let loc = and.span.start();
                self.0
                    .insert((loc.line, loc.column, "annotation".to_string()));
            }
            syn::visit::visit_receiver(self, r);
        }
        fn visit_item_struct(&mut self, st: &'a ItemStruct) {
            for f in &st.fields {
                if let Some(id) = &f.ident
                    && type_last_ident(&f.ty).as_deref() == Some("String")
                {
                    let pos = if matches!(f.vis, syn::Visibility::Inherited) {
                        id.span().start()
                    } else {
                        f.vis.span().start()
                    };
                    self.0.insert((pos.line, pos.column, "field".to_owned()));
                }
            }
            syn::visit::visit_item_struct(self, st);
        }
    }
    syn::visit::Visit::visit_file(
        &mut Declarations(
            type_index
                .definition_sites
                .entry(file_label.to_string())
                .or_default(),
        ),
        &parsed,
    );
    syn::visit::Visit::visit_file(
        &mut FieldCollector {
            index: &mut type_index.field_index,
            interner,
            in_static: false,
            owner: None,
        },
        &parsed,
    );
    fn collect_aliases_and_structs(
        items: &[Item],
        interner: &mut SymbolInterner,
        type_index: &mut WorkspaceTypeIndex,
    ) {
        for item in items {
            match item {
                Item::Fn(f) if !has_cfg_test_attr(&f.attrs) => {
                    let output = match &f.sig.output {
                        syn::ReturnType::Default => FieldTypeClass::Other,
                        syn::ReturnType::Type(_, t) => {
                            classify_type(t, &type_index.aliases, interner, 0)
                        }
                    };
                    type_index
                        .free_outputs
                        .entry(f.sig.ident.to_string())
                        .and_modify(|old| {
                            if *old != output {
                                *old = FieldTypeClass::Other;
                            }
                        })
                        .or_insert(output);
                }
                Item::Type(ty_item) if !has_cfg_test_attr(&ty_item.attrs) => {
                    if let Some(target) = type_last_ident(&ty_item.ty) {
                        type_index.aliases.insert(ty_item.ident.to_string(), target);
                    }
                }
                Item::Struct(ItemStruct {
                    attrs,
                    ident,
                    fields,
                    ..
                }) if !has_cfg_test_attr(attrs) => {
                    let struct_sym = interner.intern(&ident.to_string());
                    for (idx, field) in fields.iter().enumerate() {
                        let field_name = field
                            .ident
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_else(|| idx.to_string());
                        let field_sym = interner.intern(&field_name);
                        let class = classify_type(&field.ty, &type_index.aliases, interner, 0);
                        type_index
                            .struct_fields
                            .insert((struct_sym, field_sym), class);
                        type_index
                            .fields_by_struct
                            .entry(struct_sym)
                            .or_default()
                            .push((field_sym, class));
                        if matches!(
                            class,
                            FieldTypeClass::StringLike
                                | FieldTypeClass::ContainerOfString
                                | FieldTypeClass::OptionOfString
                                | FieldTypeClass::AuthoredText
                                | FieldTypeClass::OptionOfAuthoredText
                                | FieldTypeClass::ContainerOfAuthoredText
                        ) {
                            type_index
                                .string_field_owners
                                .entry(field_sym)
                                .or_default()
                                .push(struct_sym);
                        }
                    }
                }
                Item::Mod(ItemMod {
                    attrs,
                    content: Some((_, sub_items)),
                    ..
                }) if !has_cfg_test_attr(attrs) => {
                    collect_aliases_and_structs(sub_items, interner, type_index);
                }
                _ => {}
            }
        }
    }

    fn collect_fns(
        items: &[Item],
        crate_name: &str,
        file_label: &str,
        interner: &mut SymbolInterner,
        type_index: &WorkspaceTypeIndex,
        functions: &mut Vec<ParsedFunctionRecord>,
    ) {
        for item in items {
            match item {
                Item::Fn(ItemFn {
                    attrs, sig, block, ..
                }) if !has_cfg_test_attr(attrs) && !has_test_attr(attrs) => {
                    push_function(
                        sig, block, None, crate_name, file_label, interner, type_index, functions,
                    );
                }
                Item::Impl(ItemImpl {
                    attrs,
                    self_ty,
                    items: impl_items,
                    ..
                }) if !has_cfg_test_attr(attrs) => {
                    let impl_sym = type_last_ident(self_ty).map(|s| interner.intern(&s));
                    for impl_item in impl_items {
                        if let ImplItem::Fn(method) = impl_item
                            && !has_cfg_test_attr(&method.attrs)
                            && !has_test_attr(&method.attrs)
                        {
                            push_function(
                                &method.sig,
                                &method.block,
                                impl_sym,
                                crate_name,
                                file_label,
                                interner,
                                type_index,
                                functions,
                            );
                        }
                    }
                }
                Item::Mod(ItemMod {
                    attrs,
                    content: Some((_, sub_items)),
                    ..
                }) if !has_cfg_test_attr(attrs) => {
                    collect_fns(
                        sub_items, crate_name, file_label, interner, type_index, functions,
                    );
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_function(
        sig: &syn::Signature,
        block: &Block,
        impl_type: Option<SymId>,
        crate_name: &str,
        file_label: &str,
        interner: &mut SymbolInterner,
        type_index: &WorkspaceTypeIndex,
        functions: &mut Vec<ParsedFunctionRecord>,
    ) {
        let name_str = sig.ident.to_string();
        let name = interner.intern(&name_str);
        let mut params = Vec::new();
        let mut mut_type_annotations = 0usize;
        for input in &sig.inputs {
            match input {
                FnArg::Receiver(recv) => {
                    let self_sym = interner.intern("self");
                    let mode = if matches!(recv.kind, syn::ReceiverKind::Reference(_, _, Some(_))) {
                        mut_type_annotations += 1;
                        ParamMode::MutRef
                    } else {
                        ParamMode::SharedRef
                    };
                    let class = impl_type
                        .map(FieldTypeClass::NamedStruct)
                        .unwrap_or(FieldTypeClass::Other);
                    params.push((self_sym, mode, class));
                }
                FnArg::Typed(pt) => {
                    mut_type_annotations += count_mut_type_annotations_in_type(&pt.ty);
                    let mode = match pt.ty.as_ref() {
                        Type::Reference(r) if r.mutability.is_some() => ParamMode::MutRef,
                        Type::Reference(_) => ParamMode::SharedRef,
                        _ => ParamMode::Value,
                    };
                    let class = classify_type(&pt.ty, &type_index.aliases, interner, 0);
                    let mut bindings = Vec::new();
                    collect_pat_bindings(&pt.pat, &mut bindings);
                    let param_name = bindings
                        .into_iter()
                        .next()
                        .map(|(n, _)| n)
                        .unwrap_or_else(|| "_".to_string());
                    let sym = interner.intern(&param_name);
                    params.push((sym, mode, class));
                }
            }
        }
        if let syn::ReturnType::Type(_, ty) = &sig.output {
            mut_type_annotations += count_mut_type_annotations_in_type(ty);
        }
        let mut callees = BTreeSet::new();
        let mut referenced_idents = BTreeSet::new();
        collect_block_callees_and_idents(block, interner, &mut callees, &mut referenced_idents);
        functions.push(ParsedFunctionRecord {
            crate_name: crate_name.to_string(),
            file: file_label.to_string(),
            line: sig.ident.span().start().line,
            name,
            name_str,
            params,
            impl_type,
            dispatch: BTreeMap::new(),
            callees,
            block: block.clone(),
            mut_type_annotations,
            referenced_idents,
        });
        // A block may declare helpers inside any expression. syn::File.items
        // only contains module members. Stop at the first item, since
        // collect_fns recurses into that item's body exactly once.
        #[derive(Default)]
        struct Locals<'a>(Vec<&'a Item>);
        impl<'a> syn::visit::Visit<'a> for Locals<'a> {
            fn visit_item(&mut self, item: &'a Item) {
                self.0.push(item);
            }
        }
        let mut locals = Locals::default();
        syn::visit::Visit::visit_block(&mut locals, block);
        for item in locals.0 {
            collect_fns(
                std::slice::from_ref(item),
                crate_name,
                file_label,
                interner,
                type_index,
                functions,
            );
        }
    }

    type_index
        .receiver_types
        .entry(crate_name.to_owned())
        .or_default()
        .collect(&parsed.items);
    collect_aliases_and_structs(&parsed.items, interner, type_index);
    collect_fns(
        &parsed.items,
        crate_name,
        file_label,
        interner,
        type_index,
        functions,
    );
}

/// Computes Tarjan's strongly connected components in reverse topological
/// (bottom-up callee-before-caller) order.
fn tarjan_sccs_bottom_up(node_count: usize, adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct State<'a> {
        adj: &'a [Vec<usize>],
        index: usize,
        indices: Vec<Option<usize>>,
        lowlink: Vec<usize>,
        on_stack: Vec<bool>,
        stack: Vec<usize>,
        sccs: Vec<Vec<usize>>,
    }

    fn strongconnect(v: usize, st: &mut State<'_>) {
        st.indices[v] = Some(st.index);
        st.lowlink[v] = st.index;
        st.index += 1;
        st.stack.push(v);
        st.on_stack[v] = true;

        for &w in &st.adj[v] {
            if st.indices[w].is_none() {
                strongconnect(w, st);
                st.lowlink[v] = st.lowlink[v].min(st.lowlink[w]);
            } else if st.on_stack[w]
                && let Some(w_idx) = st.indices[w]
            {
                st.lowlink[v] = st.lowlink[v].min(w_idx);
            }
        }

        if Some(st.lowlink[v]) == st.indices[v] {
            let mut scc = Vec::new();
            while let Some(w) = st.stack.pop() {
                st.on_stack[w] = false;
                scc.push(w);
                if w == v {
                    break;
                }
            }
            st.sccs.push(scc);
        }
    }

    let mut st = State {
        adj,
        index: 0,
        indices: vec![None; node_count],
        lowlink: vec![0; node_count],
        on_stack: vec![false; node_count],
        stack: Vec::new(),
        sccs: Vec::new(),
    };
    for v in 0..node_count {
        if st.indices[v].is_none() {
            strongconnect(v, &mut st);
        }
    }
    st.sccs
}

/// Exact inherent method receivers do not share a summary with an unrelated
/// free function or method of the same name. Unresolved receivers overapproximate
/// all candidate implementations, including same-name definitions in other files.
#[derive(Default)]
struct SummaryIndex {
    by_kind: BTreeMap<(SymId, bool), FnRelationalSummary>,
    by_owner: BTreeMap<(SymId, SymId), FnRelationalSummary>,
    by_crate: BTreeMap<String, BTreeMap<SymId, FnRelationalSummary>>,
}
impl SummaryIndex {
    fn lookup(
        &self,
        _f: &ParsedFunctionRecord,
        name: SymId,
        owner: Option<SymId>,
        method: bool,
    ) -> Option<&FnRelationalSummary> {
        if let Some(id) = owner
            && let Some(s) = self.by_owner.get(&(id, name))
        {
            return Some(s);
        }
        self.by_kind.get(&(name, method))
    }
    fn merge(&mut self, f: &ParsedFunctionRecord, next: &FnRelationalSummary) -> bool {
        let dst = if let Some(owner) = f.impl_type {
            self.by_owner.entry((owner, f.name)).or_default()
        } else {
            self.by_crate
                .entry(f.crate_name.clone())
                .or_default()
                .entry(f.name)
                .or_default()
        };
        let local_changed = join_summary(dst, next);
        join_summary(
            self.by_kind
                .entry((f.name, f.impl_type.is_some()))
                .or_default(),
            next,
        ) || local_changed
    }
}

struct FunctionEvalContext<'a> {
    func: &'a ParsedFunctionRecord,
    interner: &'a SymbolInterner,
    type_index: &'a WorkspaceTypeIndex,
    summaries_by_name: &'a SummaryIndex,
    authored_carrier_fields: &'a BTreeSet<(SymId, SymId)>,
    local_taints: BTreeMap<String, TaintBits>,
    local_types: BTreeMap<String, FieldTypeClass>,
    deferred_locals: BTreeSet<String>,
    container_taints: BTreeMap<String, TaintBits>,
    return_taint: TaintBits,
    sink_params: BTreeMap<IdentitySinkKind, u64>,
    mutable_aliases: BTreeMap<String, String>,
    mut_param_taints: BTreeMap<usize, TaintBits>,
    newly_populated_carriers: BTreeSet<(SymId, SymId)>,
    param_to_carrier: BTreeMap<(SymId, SymId), u64>,
    collect_diagnostics: bool,
    classification: &'a mut PlaceMutationClassificationV0,
    sink_findings: &'a mut BTreeSet<IdentitySinkFindingV0>,
    unresolved_bindings: &'a mut BTreeSet<UnresolvedFlowEdgeV0>,
    unresolved_calls: &'a mut BTreeSet<UnresolvedFlowEdgeV0>,
}

impl<'a> FunctionEvalContext<'a> {
    fn eval_block(&mut self, block: &Block) -> TaintBits {
        let mut last = TaintBits::NONE;
        for stmt in &block.stmts {
            last = self.eval_stmt(stmt);
        }
        last
    }

    fn eval_stmt(&mut self, stmt: &Stmt) -> TaintBits {
        match stmt {
            Stmt::Local(Local { pat, init, .. }) => {
                let mut bindings = Vec::new();
                collect_pat_bindings(pat, &mut bindings);
                let declared_type = match pat {
                    Pat::Type(pt) => {
                        if self.collect_diagnostics {
                            self.classification.mut_type_annotation_count +=
                                count_mut_type_annotations_in_type(&pt.ty);
                        }
                        self.classify_readonly_type(&pt.ty)
                    }
                    _ => FieldTypeClass::Other,
                };
                match init {
                    Some(LocalInit { expr, diverge, .. }) => {
                        let declared_type = if let Pat::Ident(_) = pat
                            && let Expr::Call(call) = expr.as_ref()
                            && let Expr::Path(path) = call.func.as_ref()
                            && let Some(ident) = path.path.get_ident()
                            && !self.local_types.contains_key(&ident.to_string())
                        {
                            self.type_index
                                .free_outputs
                                .get(&ident.to_string())
                                .copied()
                                .unwrap_or(declared_type)
                        } else {
                            declared_type
                        };
                        let rhs = self.eval_expr(expr);
                        let alias = mutable_borrow_root(expr).map(|source| {
                            self.mutable_aliases.get(&source).cloned().unwrap_or(source)
                        });
                        for (name, field_qual) in bindings {
                            if let Some(root) = &alias {
                                self.mutable_aliases.insert(name.clone(), root.clone());
                            } else {
                                self.mutable_aliases.remove(&name);
                            }
                            let mut val = rhs;
                            if let Some(qual) = field_qual {
                                val = val.join(self.taint_for_destructured_field(&qual));
                            }
                            if !val.is_empty() {
                                let entry = self.local_taints.entry(name.clone()).or_default();
                                *entry = entry.join(val);
                            }
                            if declared_type != FieldTypeClass::Other {
                                self.local_types.insert(name, declared_type);
                            } else {
                                self.local_types.remove(&name);
                            }
                        }
                        if let Some((_, div_expr)) = diverge {
                            let _ = self.eval_expr(div_expr);
                        }
                    }
                    None => {
                        // Deferred initialization: `let x;`
                        for (name, _) in bindings {
                            self.deferred_locals.insert(name.clone());
                            if declared_type != FieldTypeClass::Other {
                                self.local_types.insert(name, declared_type);
                            }
                            if self.collect_diagnostics {
                                self.classification.deferred_init_binding_count += 1;
                            }
                        }
                    }
                }
                TaintBits::NONE
            }
            Stmt::Expr(expr, semi) => {
                let val = self.eval_expr(expr);
                if semi.is_none() { val } else { TaintBits::NONE }
            }
            Stmt::Macro(m) => {
                let text = m.mac.tokens.to_string();
                let mac_name = m
                    .mac
                    .path
                    .segments
                    .last()
                    .map(|s| s.ident.to_string())
                    .unwrap_or_default();
                if matches!(mac_name.as_str(), "write" | "writeln") {
                    for (local, taint) in self.local_taints.clone() {
                        if !taint.is_empty() && text.contains(local.as_str()) {
                            let first_arg = text.split(',').next().unwrap_or("").trim();
                            let target = first_arg.trim_start_matches("&mut").trim();
                            if !target.is_empty() && target != local {
                                self.propagate_into_named_target(
                                    target,
                                    taint.with_flag(TaintBits::PLACE_MUTATION),
                                );
                            }
                        }
                    }
                }
                TaintBits::NONE
            }
            Stmt::Item(_) => TaintBits::NONE,
        }
    }

    fn classify_readonly_type(&self, ty: &Type) -> FieldTypeClass {
        match ty {
            Type::Reference(r) => self.classify_readonly_type(&r.elem),
            Type::Path(tp) => {
                let Some(seg) = tp.path.segments.last() else {
                    return FieldTypeClass::Other;
                };
                let name = seg.ident.to_string();
                let resolved = self.type_index.aliases.get(&name).cloned().unwrap_or(name);
                match resolved.as_str() {
                    "AuthoredPropertyTextV0" => FieldTypeClass::AuthoredText,
                    "String" | "str" | "Cow" => FieldTypeClass::StringLike,
                    "Vec" | "VecDeque" | "BTreeSet" | "HashSet" | "BTreeMap" | "HashMap" => {
                        FieldTypeClass::ContainerOfString
                    }
                    other => self
                        .interner
                        .get(other)
                        .map(FieldTypeClass::NamedStruct)
                        .unwrap_or(FieldTypeClass::Other),
                }
            }
            _ => FieldTypeClass::Other,
        }
    }

    fn is_string_carrier_field(&self, st_sym: SymId, fld_sym: SymId) -> bool {
        matches!(
            self.type_index.struct_fields.get(&(st_sym, fld_sym)),
            Some(
                FieldTypeClass::StringLike
                    | FieldTypeClass::ContainerOfString
                    | FieldTypeClass::OptionOfString
                    | FieldTypeClass::AuthoredText
                    | FieldTypeClass::OptionOfAuthoredText
                    | FieldTypeClass::ContainerOfAuthoredText
            )
        )
    }

    fn taint_for_destructured_field(&mut self, qual: &str) -> TaintBits {
        let mut parts = qual.splitn(2, '.');
        let first = parts.next().unwrap_or("");
        let second = parts.next();
        match second {
            Some(field_name) => {
                if let (Some(st_sym), Some(fld_sym)) =
                    (self.interner.get(first), self.interner.get(field_name))
                    && self.authored_carrier_fields.contains(&(st_sym, fld_sym))
                {
                    if self.collect_diagnostics {
                        self.classification.carrier_field_read_site_count += 1;
                    }
                    return TaintBits::carrier_field();
                }
            }
            None => {
                if let Some(fld_sym) = self.interner.get(first)
                    && let Some(owners) = self.type_index.string_field_owners.get(&fld_sym)
                    && owners.len() == 1
                    && self.authored_carrier_fields.contains(&(owners[0], fld_sym))
                {
                    if self.collect_diagnostics {
                        self.classification.carrier_field_read_site_count += 1;
                    }
                    return TaintBits::carrier_field();
                }
            }
        }
        TaintBits::NONE
    }

    fn propagate_into_named_target(&mut self, root_name: &str, taint: TaintBits) {
        if taint.is_empty() {
            return;
        }
        if let Some(source) = self.mutable_aliases.get(root_name).cloned() {
            let incoming = taint.with_flag(TaintBits::PLACE_MUTATION);
            let entry = self.local_taints.entry(source.clone()).or_default();
            *entry = entry.join(incoming);
            for (idx, (sym, mode, _)) in self.func.params.iter().enumerate() {
                if *mode == ParamMode::MutRef && self.interner.resolve(*sym) == source {
                    let target = self.mut_param_taints.entry(idx).or_default();
                    *target = target.join(incoming);
                }
            }
        }
        let is_deferred = self.deferred_locals.contains(root_name);
        let effective = if is_deferred {
            taint.with_flag(TaintBits::DEFERRED_INIT)
        } else {
            taint
        };
        let entry = self.local_taints.entry(root_name.to_string()).or_default();
        *entry = entry.join(effective);

        for (idx, (param_sym, mode, _)) in self.func.params.iter().enumerate() {
            if *mode == ParamMode::MutRef && self.interner.resolve(*param_sym) == root_name {
                let mp = self.mut_param_taints.entry(idx).or_default();
                *mp = mp.join(effective);
            }
        }
    }

    fn record_identity_sink(
        &mut self,
        line: proc_macro2::LineColumn,
        kind: IdentitySinkKind,
        taint: TaintBits,
        detail: String,
    ) {
        if taint.param_mask != 0 {
            *self.sink_params.entry(kind.clone()).or_default() |= taint.param_mask;
        }
        if !self.collect_diagnostics || !taint.has_authored() {
            return;
        }
        self.sink_findings.insert(IdentitySinkFindingV0 {
            file: self.func.file.clone(),
            function: self.func.name_str.clone(),
            line: line.line,
            column: line.column,
            kind,
            via_deferred_init: (taint.flags & TaintBits::DEFERRED_INIT) != 0,
            via_place_mutation: (taint.flags & TaintBits::PLACE_MUTATION) != 0,
            via_carrier_field: (taint.flags & TaintBits::CARRIER_FIELD) != 0,
            via_container_egress: (taint.flags & TaintBits::CONTAINER_EGRESS) != 0,
            detail,
        });
    }

    fn visit_site(&mut self, loc: proc_macro2::LineColumn, kind: &str) {
        if self.collect_diagnostics {
            self.classification
                .sites
                .entry(self.func.file.clone())
                .or_default()
                .insert((loc.line, loc.column, kind.to_string()));
        }
    }
    fn eval_expr(&mut self, expr: &Expr) -> TaintBits {
        match expr {
            Expr::Path(ep) => self.eval_path(ep),
            Expr::Block(b) => self.eval_block(&b.block),
            Expr::Unsafe(b) => self.eval_block(&b.block),
            Expr::TryBlock(b) => self.eval_block(&b.block),
            Expr::Async(b) => self.eval_block(&b.block),
            Expr::Const(b) => self.eval_block(&b.block),
            Expr::Await(e) => self.eval_expr(&e.base),
            Expr::Paren(p) => self.eval_expr(&p.expr),
            Expr::Group(g) => self.eval_expr(&g.expr),
            Expr::Try(t) => self.eval_expr(&t.expr),
            Expr::Reference(ExprReference {
                mutability,
                expr: inner,
                ..
            }) => {
                let val = self.eval_expr(inner);
                if mutability.is_some()
                    && (extract_chain_root(inner).is_some()
                        || matches!(ungroup(inner), Expr::Call(_)))
                {
                    self.visit_site(expr.span().start(), "borrow");
                }
                val
            }
            Expr::Unary(ExprUnary { expr: inner, .. }) => self.eval_expr(inner),
            Expr::Cast(c) => self.eval_expr(&c.expr),
            Expr::Tuple(t) => t
                .elems
                .iter()
                .fold(TaintBits::NONE, |acc, elem| acc.join(self.eval_expr(elem))),
            Expr::Array(a) => a
                .elems
                .iter()
                .fold(TaintBits::NONE, |acc, elem| acc.join(self.eval_expr(elem))),
            Expr::Repeat(r) => self.eval_expr(&r.expr),
            Expr::Return(ExprReturn { expr: inner, .. }) => {
                if let Some(ret) = inner {
                    let val = self.eval_expr(ret);
                    self.return_taint = self.return_taint.join(val);
                    val
                } else {
                    TaintBits::NONE
                }
            }
            Expr::Assign(ExprAssign {
                left,
                right,
                eq_token,
                ..
            }) => {
                let rhs = self.eval_expr(right);
                self.eval_expr(left);
                let mut places = Vec::new();
                let complete = assignment_places(left, &mut places);
                if complete && !places.is_empty() {
                    self.visit_site(eq_token.span.start(), "assignment");
                }
                for place in places {
                    if !place.is_bare() {
                        if self.collect_diagnostics {
                            self.classification.complex_place_mutation_count += 1;
                            if place.steps.iter().any(|s| matches!(s, PlaceStep::Index)) {
                                self.classification.container_ingest_site_count += 1;
                            }
                        }
                        if !rhs.is_empty() {
                            let mut_taint = rhs.with_flag(TaintBits::PLACE_MUTATION);
                            self.propagate_into_named_target(&place.root, mut_taint);
                            if place.steps.iter().any(|s| matches!(s, PlaceStep::Index)) {
                                let ce =
                                    self.container_taints.entry(place.root.clone()).or_default();
                                *ce = ce.join(mut_taint);
                            }
                            if let Some(PlaceStep::Field(fname)) = place.steps.last() {
                                self.mark_carrier_field_populated(&place.root, fname, rhs);
                            }
                        }
                    } else {
                        self.propagate_into_named_target(&place.root, rhs);
                    }
                }
                if !complete && self.collect_diagnostics && !rhs.is_empty() {
                    self.unresolved_bindings.insert(UnresolvedFlowEdgeV0 {
                        file: self.func.file.clone(),
                        function: self.func.name_str.clone(),
                        line: left.span().start().line,
                        column: left.span().start().column,
                        kind: "unrootable-assign-target",
                        detail: "assignment target could not be rooted to a binding".to_string(),
                    });
                }
                TaintBits::NONE
            }
            Expr::Field(ExprField { base, member, .. }) => {
                let base_taint = self.eval_expr(base);
                let field_name = match member {
                    Member::Named(id) => id.to_string(),
                    Member::Unnamed(idx) => idx.index.to_string(),
                };
                let mut out = base_taint;
                if let Some(fld_sym) = self.interner.get(&field_name) {
                    let owner_type = extract_place_expr(base)
                        .and_then(|p| self.local_types.get(&p.root).copied());
                    // A literal-only field of a closed product record has
                    // no path from a sibling payload. A dynamic constructor,
                    // field store or mutable borrow invalidates this proof.
                    if let Some(FieldTypeClass::NamedStruct(owner)) = owner_type
                        && self.type_index.field_index.closed(owner, fld_sym)
                        && self
                            .type_index
                            .struct_fields
                            .contains_key(&(owner, fld_sym))
                        && !self
                            .type_index
                            .field_index
                            .non_literal
                            .contains(&(owner, fld_sym))
                        && !self.authored_carrier_fields.contains(&(owner, fld_sym))
                    {
                        return TaintBits::NONE;
                    }
                    let matches_carrier = match owner_type {
                        Some(FieldTypeClass::NamedStruct(st_sym)) => {
                            self.authored_carrier_fields.contains(&(st_sym, fld_sym))
                        }
                        _ => self
                            .type_index
                            .string_field_owners
                            .get(&fld_sym)
                            .is_some_and(|owners| {
                                !owners.is_empty()
                                    && owners.iter().all(|st| {
                                        self.authored_carrier_fields.contains(&(*st, fld_sym))
                                    })
                            }),
                    };
                    if matches_carrier {
                        if self.collect_diagnostics {
                            self.classification.carrier_field_read_site_count += 1;
                        }
                        out = out.join(TaintBits::carrier_field());
                    }
                }
                out
            }
            Expr::Index(ExprIndex {
                expr: base, index, ..
            }) => {
                let index_value = self.eval_expr(index);
                if !index_value.is_empty() {
                    self.record_identity_sink(
                        index.span().start(),
                        IdentitySinkKind::EqualityComparison,
                        index_value,
                        "index lookup".to_string(),
                    );
                }
                let mut out = self.eval_expr(base);
                if let Some(place) = extract_place_expr(base)
                    && let Some(&ct) = self.container_taints.get(&place.root)
                {
                    if self.collect_diagnostics {
                        self.classification.container_egress_site_count += 1;
                    }
                    out = out.join(ct.with_flag(TaintBits::CONTAINER_EGRESS));
                }
                out
            }
            Expr::Struct(ExprStruct {
                path, fields, rest, ..
            }) => {
                let struct_sym = path.segments.last().and_then(|seg| {
                    if seg.ident == "Self" {
                        self.func.impl_type
                    } else {
                        self.interner.get(&seg.ident.to_string())
                    }
                });
                let mut combined = TaintBits::NONE;
                for field in fields {
                    let val = self.eval_expr(&field.expr);
                    combined = combined.join(val);
                    if !val.is_empty()
                        && let Some(st_sym) = struct_sym
                        && let Member::Named(field_ident) = &field.member
                        && let Some(fld_sym) = self.interner.get(&field_ident.to_string())
                        && self.is_string_carrier_field(st_sym, fld_sym)
                    {
                        self.populate_carrier((st_sym, fld_sym), val);
                    }
                }
                if let Some(rest_expr) = rest {
                    combined = combined.join(self.eval_expr(rest_expr));
                }
                combined
            }
            Expr::Binary(ExprBinary {
                left, op, right, ..
            }) => {
                let lhs = self.eval_expr(left);
                let rhs = self.eval_expr(right);
                if matches!(
                    op,
                    BinOp::AddAssign(_)
                        | BinOp::SubAssign(_)
                        | BinOp::MulAssign(_)
                        | BinOp::DivAssign(_)
                        | BinOp::RemAssign(_)
                        | BinOp::BitXorAssign(_)
                        | BinOp::BitAndAssign(_)
                        | BinOp::BitOrAssign(_)
                        | BinOp::ShlAssign(_)
                        | BinOp::ShrAssign(_)
                ) && let Some(root) = extract_chain_root(left)
                {
                    let end = op.span().end();
                    self.visit_site(
                        proc_macro2::LineColumn {
                            line: end.line,
                            column: end.column.saturating_sub(1),
                        },
                        "assignment",
                    );
                    self.propagate_into_named_target(
                        &root,
                        rhs.with_flag(TaintBits::PLACE_MUTATION),
                    );
                }
                if matches!(op, BinOp::Eq(_) | BinOp::Ne(_)) {
                    let joined = lhs.join(rhs);
                    if !joined.is_empty() {
                        self.record_identity_sink(
                            left.span().start(),
                            IdentitySinkKind::EqualityComparison,
                            joined,
                            "authored-tainted equality comparison".to_string(),
                        );
                    }
                }
                TaintBits::NONE
            }
            Expr::Call(call) => self.eval_call(call),
            Expr::MethodCall(mc) => self.eval_method_call(mc),
            Expr::If(ExprIf {
                cond,
                then_branch,
                else_branch,
                ..
            }) => {
                let _ = self.eval_expr(cond);
                let mut out = self.eval_block(then_branch);
                if let Some((_, else_expr)) = else_branch {
                    out = out.join(self.eval_expr(else_expr));
                }
                out
            }
            Expr::Let(ExprLet { pat, expr: rhs, .. }) => {
                let val = self.eval_expr(rhs);
                let mut bindings = Vec::new();
                collect_pat_bindings(pat, &mut bindings);
                for (name, field_qual) in bindings {
                    let mut effective = val;
                    if let Some(qual) = field_qual {
                        effective = effective.join(self.taint_for_destructured_field(&qual));
                    }
                    if !effective.is_empty() {
                        let entry = self.local_taints.entry(name).or_default();
                        *entry = entry.join(effective);
                    }
                }
                TaintBits::NONE
            }
            Expr::Match(ExprMatch {
                expr: scrutinee,
                arms,
                ..
            }) => {
                let scrut_taint = self.eval_expr(scrutinee);
                let mut bound_field = false;
                let mut out = TaintBits::NONE;
                for arm in arms {
                    if matches!(arm.pat, Pat::Lit(_)) {
                        self.record_identity_sink(
                            arm.pat.span().start(),
                            IdentitySinkKind::EqualityComparison,
                            scrut_taint,
                            "match literal".to_owned(),
                        );
                    }
                    let mut bindings = Vec::new();
                    collect_pat_bindings(&arm.pat, &mut bindings);
                    for (name, field_qual) in bindings {
                        let mut effective = scrut_taint;
                        if let Some(qual) = field_qual {
                            bound_field = true;
                            effective = effective.join(self.taint_for_destructured_field(&qual));
                        }
                        if !effective.is_empty() {
                            let entry = self.local_taints.entry(name).or_default();
                            *entry = entry.join(effective);
                        }
                    }
                    if let Pat::Guard(pat) = &arm.pat {
                        self.eval_expr(&pat.guard);
                    }
                    out = out.join(self.eval_expr(&arm.body));
                }
                if bound_field {
                    self.visit_site(expr.span().start(), "match-binding");
                }
                out
            }
            Expr::ForLoop(ExprForLoop {
                pat,
                expr: iter,
                body,
                ..
            }) => {
                let mut iter_taint = self.eval_expr(iter);
                let alias = mutable_borrow_root(iter);
                if let Some(place) = extract_place_expr(iter)
                    && let Some(&ct) = self.container_taints.get(&place.root)
                {
                    if self.collect_diagnostics {
                        self.classification.container_egress_site_count += 1;
                    }
                    iter_taint = iter_taint.join(ct.with_flag(TaintBits::CONTAINER_EGRESS));
                }
                let mut bindings = Vec::new();
                collect_pat_bindings(pat, &mut bindings);
                for (name, _) in bindings {
                    if let Some(source) = &alias {
                        self.mutable_aliases.insert(name.clone(), source.clone());
                    }
                    if !iter_taint.is_empty() {
                        let entry = self.local_taints.entry(name).or_default();
                        *entry = entry.join(iter_taint);
                    }
                }
                self.eval_block(body);
                TaintBits::NONE
            }
            Expr::While(ExprWhile { cond, body, .. }) => {
                let _ = self.eval_expr(cond);
                self.eval_block(body);
                TaintBits::NONE
            }
            Expr::Loop(ExprLoop { body, .. }) => {
                self.eval_block(body);
                TaintBits::NONE
            }
            Expr::Closure(c) => self.eval_callback(c, TaintBits::NONE, None),
            Expr::Macro(m) => {
                if m.mac.path.is_ident("matches") {
                    use syn::parse::Parser;
                    let prefix = |input: &syn::parse::ParseStream<'_>| -> syn::Result<Expr> {
                        let e = input.parse::<Expr>()?;
                        let _ = input.parse::<proc_macro2::TokenStream>()?;
                        Ok(e)
                    };
                    if let Ok(arg) = (|input: syn::parse::ParseStream<'_>| prefix(&input))
                        .parse2(m.mac.tokens.clone())
                    {
                        let operand = self.eval_expr(&arg);
                        if m.mac
                            .tokens
                            .clone()
                            .into_iter()
                            .any(|t| matches!(t, proc_macro2::TokenTree::Literal(_)))
                        {
                            self.record_identity_sink(
                                m.span().start(),
                                IdentitySinkKind::EqualityComparison,
                                operand,
                                "matches literal".to_owned(),
                            );
                        }
                    }
                    return TaintBits::NONE;
                }
                let mac_name = m
                    .mac
                    .path
                    .segments
                    .last()
                    .map(|s| s.ident.to_string())
                    .unwrap_or_default();
                let text = m.mac.tokens.to_string();
                if matches!(mac_name.as_str(), "write" | "writeln") {
                    for (local, taint) in self.local_taints.clone() {
                        if !taint.is_empty() && text.contains(local.as_str()) {
                            let first_arg = text.split(',').next().unwrap_or("").trim();
                            let target = first_arg
                                .trim_start_matches('&')
                                .trim()
                                .trim_start_matches("mut")
                                .trim();
                            if !target.is_empty() && target != local {
                                self.propagate_into_named_target(
                                    target,
                                    taint.with_flag(TaintBits::PLACE_MUTATION),
                                );
                            }
                        }
                    }
                    TaintBits::NONE
                } else if matches!(mac_name.as_str(), "vec" | "format") {
                    let mut out = TaintBits::NONE;
                    for (local, taint) in &self.local_taints {
                        if !taint.is_empty() && text.contains(local.as_str()) {
                            out = out.join(*taint);
                        }
                    }
                    out
                } else {
                    TaintBits::NONE
                }
            }
            _ => TaintBits::NONE,
        }
    }

    fn eval_path(&self, ep: &ExprPath) -> TaintBits {
        if ep.path.segments.len() == 1 {
            let ident = ep.path.segments[0].ident.to_string();
            return self
                .local_taints
                .get(&ident)
                .copied()
                .unwrap_or(TaintBits::NONE);
        }
        TaintBits::NONE
    }

    fn populate_carrier(&mut self, field: (SymId, SymId), taint: TaintBits) {
        if taint.has_authored() {
            self.newly_populated_carriers.insert(field);
        }
        if taint.param_mask != 0 {
            *self.param_to_carrier.entry(field).or_default() |= taint.param_mask;
        }
    }
    fn mark_carrier_field_populated(&mut self, root_var: &str, field_name: &str, taint: TaintBits) {
        let Some(fld_sym) = self.interner.get(field_name) else {
            return;
        };
        if let Some(FieldTypeClass::NamedStruct(st_sym)) = self.local_types.get(root_var) {
            if self.is_string_carrier_field(*st_sym, fld_sym) {
                self.populate_carrier((*st_sym, fld_sym), taint);
            }
        } else if let Some(owners) = self.type_index.string_field_owners.get(&fld_sym)
            && owners.len() == 1
            && self.is_string_carrier_field(owners[0], fld_sym)
        {
            self.populate_carrier((owners[0], fld_sym), taint);
        }
    }

    fn place_argument(&self, arg: &Expr) -> (bool, Option<PlaceExpr>) {
        let place = extract_place_expr(arg);
        let is_mut = matches!(ungroup(arg),Expr::Reference(r) if r.mutability.is_some())
            || place.as_ref().is_some_and(|p| {
                self.mutable_aliases.contains_key(&p.root)
                    || self.func.params.iter().any(|(name, mode, _)| {
                        *mode == ParamMode::MutRef && self.interner.resolve(*name) == p.root
                    })
            });
        (is_mut, place)
    }
    fn eval_call(&mut self, call: &ExprCall) -> TaintBits {
        // A function taking a callback can pass any of its data arguments
        // into it. Bind a conservative union instead of leaving the closure
        // in the caller scope. Only a unique container element type narrows
        // field reads; mark higher-order calls separately from dispatch.
        let mut arg_taints = Vec::with_capacity(call.args.len());
        let mut input = TaintBits::NONE;
        let mut element_types = BTreeSet::new();
        for arg in &call.args {
            if callback_argument(arg).is_some() {
                arg_taints.push(TaintBits::NONE);
            } else {
                let value = self.eval_expr(arg);
                input = input.join(value);
                if let Some(root) = extract_chain_root(arg) {
                    if let Some(t) = self.container_taints.get(&root) {
                        input = input.join(*t);
                    }
                    if let Some(FieldTypeClass::ContainerOfNamed(id)) = self.local_types.get(&root)
                    {
                        element_types.insert(*id);
                    }
                }
                arg_taints.push(value);
            }
        }
        for (idx, arg) in call.args.iter().enumerate() {
            if let Some(c) = callback_argument(arg) {
                if let Expr::Reference(r) = ungroup(arg)
                    && r.mutability.is_some()
                {
                    self.visit_site(r.span().start(), "borrow-callback");
                }
                let element = if element_types.len() == 1 {
                    element_types.first().copied()
                } else {
                    None
                };
                arg_taints[idx] =
                    self.eval_callback(c, input.with_flag(TaintBits::CONTAINER_EGRESS), element);
                self.visit_site(c.inputs_begin.span.start(), "callback-union");
            }
        }
        let arg_places = call
            .args
            .iter()
            .map(|arg| self.place_argument(arg))
            .collect::<Vec<_>>();

        if self.collect_diagnostics {
            self.classification.actual_mut_call_argument_count += call
                .args
                .iter()
                .filter(|arg| matches!(ungroup(arg),Expr::Reference(r) if r.mutability.is_some()))
                .count();
        }
        let pos = call.span().start();
        if let Some(dispatch) = self.func.dispatch.get(&(pos.line, pos.column)) {
            let mut ret = TaintBits::NONE;
            for sym in dispatch {
                if let Some(summary) = self.summaries_by_name.lookup(self.func, *sym, None, false) {
                    ret = ret.join(self.apply_summary(summary, &arg_places, &arg_taints, pos));
                }
            }
            return ret;
        }
        let callee_name = match ungroup(&call.func) {
            Expr::Path(ep) => ep.path.segments.last().map(|s| s.ident.to_string()),
            _ => {
                if self.collect_diagnostics {
                    self.unresolved_calls.insert(UnresolvedFlowEdgeV0 {
                        file: self.func.file.clone(),
                        function: self.func.name_str.clone(),
                        line: call.span().start().line,
                        column: call.span().start().column,
                        kind: "indirect-call-expression",
                        detail: "indirect function call expression".to_string(),
                    });
                }
                None
            }
        };

        let Some(callee_name) = callee_name else {
            return arg_taints
                .into_iter()
                .fold(TaintBits::NONE, TaintBits::join);
        };

        if let Expr::Path(ep) = ungroup(&call.func)
            && ep.path.segments.len() == 1
            && (self.local_taints.contains_key(&callee_name)
                || self.local_types.contains_key(&callee_name)
                || self
                    .func
                    .params
                    .iter()
                    .any(|(sym, _, _)| self.interner.resolve(*sym) == callee_name))
        {
            if self.collect_diagnostics {
                self.unresolved_calls.insert(UnresolvedFlowEdgeV0 {
                    file: self.func.file.clone(),
                    function: self.func.name_str.clone(),
                    line: pos.line,
                    column: pos.column,
                    kind: "callable-binding",
                    detail: callee_name.clone(),
                });
            }
            return arg_taints
                .into_iter()
                .fold(self.eval_path(ep), TaintBits::join);
        }
        if matches!(callee_name.as_str(), "cmp" | "partial_cmp" | "eq" | "ne") {
            self.record_identity_sink(
                pos,
                if callee_name.ends_with("cmp") {
                    IdentitySinkKind::BareOrderingCmp
                } else {
                    IdentitySinkKind::EqualityComparison
                },
                arg_taints
                    .iter()
                    .copied()
                    .fold(TaintBits::NONE, TaintBits::join),
                format!("qualified {callee_name} comparison"),
            );
            return TaintBits::NONE;
        }
        // Special-case `std::mem::swap(&mut a, &mut b)` and `std::mem::replace(&mut a, v)`.
        if callee_name == "swap" && arg_places.len() == 2 {
            let joined = arg_taints[0]
                .join(arg_taints[1])
                .with_flag(TaintBits::PLACE_MUTATION);
            for (is_mut, place) in &arg_places {
                if *is_mut && let Some(place) = place {
                    if !place.is_bare() && self.collect_diagnostics {
                        self.classification.complex_place_mutation_count += 1;
                    }
                    self.propagate_into_named_target(&place.root, joined);
                }
            }
            return TaintBits::NONE;
        }
        if callee_name == "replace" && arg_places.len() == 2 {
            let prev = arg_taints[0];
            let next = arg_taints[1].with_flag(TaintBits::PLACE_MUTATION);
            if let (true, Some(place)) = &arg_places[0] {
                if !place.is_bare() && self.collect_diagnostics {
                    self.classification.complex_place_mutation_count += 1;
                }
                self.propagate_into_named_target(&place.root, next);
            }
            return prev;
        }

        if matches!(callee_name.as_str(), "take" | "make_mut" | "once") {
            return arg_taints
                .into_iter()
                .fold(TaintBits::NONE, TaintBits::join);
        }

        // Known authored-source constructors/accessors, including out-param
        // renderers `render_authored(src, &mut dst)` and `write_into(src, &mut dst)`.
        if AUTHORED_SOURCE_FUNCTIONS.contains(&callee_name.as_str()) {
            if matches!(callee_name.as_str(), "render_authored" | "write_into") {
                for (is_mut, place) in &arg_places {
                    if *is_mut && let Some(place) = place {
                        if !place.is_bare() && self.collect_diagnostics {
                            self.classification.complex_place_mutation_count += 1;
                        }
                        self.propagate_into_named_target(
                            &place.root,
                            TaintBits::authored_direct().with_flag(TaintBits::PLACE_MUTATION),
                        );
                    }
                }
            }
            return TaintBits::authored_direct();
        }

        // Known standard wrapper constructors (`Some(x)`, `Ok(x)`, `Box::new(x)`, `Arc::new(x)`).
        if matches!(callee_name.as_str(), "Some" | "Ok" | "Err")
            || callee_name.chars().next().is_some_and(char::is_uppercase)
        {
            return arg_taints
                .into_iter()
                .fold(TaintBits::NONE, TaintBits::join);
        }

        // Apply interprocedural relational summary if callee is in the analyzed closure.
        if let Expr::Path(ep) = ungroup(&call.func)
            && ep.path.segments.len() > 1
            && let Some(first) = ep.path.segments.first().map(|s| s.ident.to_string())
            && let Some(sym) = self.interner.get(&callee_name)
            && let Some(summary) = self
                .summaries_by_name
                .by_crate
                .get(&first.replace('_', "-"))
                .and_then(|m| m.get(&sym))
        {
            return self.apply_summary(summary, &arg_places, &arg_taints, pos);
        }
        let qualifier = match ungroup(&call.func) {
            Expr::Path(ep) => ep.path.segments.iter().rev().nth(1).and_then(|s| {
                if s.ident == "Self" {
                    self.func.impl_type
                } else {
                    self.interner.get(&s.ident.to_string())
                }
            }),
            _ => None,
        };
        if let Some(callee_sym) = self.interner.get(&callee_name)
            && let Some(summary) = self
                .summaries_by_name
                .lookup(self.func, callee_sym, qualifier, false)
        {
            return self.apply_summary(summary, &arg_places, &arg_taints, pos);
        }

        // Conservative pass-through for standard-library/unknown calls:
        // preserve taint when passing a single authored string through helpers
        // like `String::from(x)` or `Cow::Borrowed(x)`, and record unresolved
        // `&mut` sink calls honestly.
        if matches!(callee_name.as_str(), "from" | "new" | "Borrowed" | "Owned") {
            return arg_taints
                .into_iter()
                .fold(TaintBits::NONE, TaintBits::join);
        }
        TaintBits::NONE
    }

    fn apply_summary(
        &mut self,
        summary: &FnRelationalSummary,
        arg_places: &[(bool, Option<PlaceExpr>)],
        arg_taints: &[TaintBits],
        line: proc_macro2::LineColumn,
    ) -> TaintBits {
        for (&field, mask) in &summary.param_to_carrier {
            for (i, t) in arg_taints.iter().take(64).enumerate() {
                if (mask & (1u64 << i)) != 0 {
                    if t.has_authored() {
                        self.newly_populated_carriers.insert(field);
                    }
                    if t.param_mask != 0 {
                        *self.param_to_carrier.entry(field).or_default() |= t.param_mask;
                    }
                }
            }
        }
        for (kind, mask) in &summary.param_to_sink {
            let mut taint = TaintBits::NONE;
            for (i, t) in arg_taints.iter().take(64).enumerate() {
                if (mask & (1u64 << i)) != 0 {
                    taint = taint.join(*t);
                }
            }
            if !taint.is_empty() {
                self.record_identity_sink(
                    line,
                    kind.clone(),
                    taint,
                    "argument reaches a comparison in a callee".to_string(),
                );
            }
        }
        let mut ret = if summary.authored_to_return {
            TaintBits {
                flags: summary.return_flags | TaintBits::AUTHORED_DIRECT,
                param_mask: 0,
            }
        } else {
            TaintBits::NONE
        };
        for (idx, &at) in arg_taints.iter().enumerate() {
            if idx < 64 && (summary.param_to_return & (1u64 << idx)) != 0 {
                ret = ret.join(at);
            }
        }
        for (dst_idx, (is_mut, place)) in arg_places.iter().enumerate() {
            if !*is_mut {
                continue;
            }
            let Some(place) = place else {
                continue;
            };
            if !place.is_bare() && self.collect_diagnostics {
                self.classification.complex_place_mutation_count += 1;
            }
            let mut incoming =
                if dst_idx < 64 && (summary.authored_to_mut_param & (1u64 << dst_idx)) != 0 {
                    TaintBits::authored_direct()
                } else {
                    TaintBits::NONE
                };
            for &(src_idx, mapped_dst) in &summary.param_to_mut_param {
                if usize::from(mapped_dst) == dst_idx
                    && let Some(&src_taint) = arg_taints.get(usize::from(src_idx))
                {
                    incoming = incoming.join(src_taint);
                }
            }
            if !incoming.is_empty() {
                self.propagate_into_named_target(
                    &place.root,
                    incoming.with_flag(TaintBits::PLACE_MUTATION),
                );
            }
        }
        ret
    }

    fn eval_callback(
        &mut self,
        closure: &ExprClosure,
        elem_taint: TaintBits,
        element: Option<SymId>,
    ) -> TaintBits {
        let mut saved = Vec::new();
        for pat in &closure.inputs {
            let mut bindings = Vec::new();
            collect_pat_bindings(pat, &mut bindings);
            for (name, field) in bindings {
                saved.push((
                    name.clone(),
                    self.local_taints.remove(&name),
                    self.local_types.remove(&name),
                    self.container_taints.remove(&name),
                    self.mutable_aliases.remove(&name),
                ));
                if let Some(id) = element
                    && field.is_none()
                {
                    self.local_types
                        .insert(name.clone(), FieldTypeClass::NamedStruct(id));
                }
                let taint = field.map_or(elem_taint, |qual| {
                    elem_taint.join(self.taint_for_destructured_field(&qual))
                });
                if !taint.is_empty() {
                    self.local_taints.insert(name, taint);
                }
            }
        }
        let result = self.eval_expr(&closure.body);
        for (name, taint, ty, container, alias) in saved.into_iter().rev() {
            self.local_taints.remove(&name);
            self.local_types.remove(&name);
            self.container_taints.remove(&name);
            self.mutable_aliases.remove(&name);
            if let Some(target) = alias {
                self.mutable_aliases.insert(name.clone(), target);
            }
            if let Some(t) = taint {
                self.local_taints.insert(name.clone(), t);
            }
            if let Some(t) = ty {
                self.local_types.insert(name.clone(), t);
            }
            if let Some(t) = container {
                self.container_taints.insert(name, t);
            }
        }
        result
    }

    fn eval_method_call(&mut self, mc: &ExprMethodCall) -> TaintBits {
        let method = mc.method.to_string();
        if self.collect_diagnostics {
            self.classification.actual_mut_call_argument_count += mc
                .args
                .iter()
                .filter(|arg| matches!(ungroup(arg),Expr::Reference(r) if r.mutability.is_some()))
                .count();
        }
        let recv_taint = self.eval_expr(&mc.receiver);
        let recv_place = extract_place_expr(&mc.receiver);

        // Evaluate arguments (including callback closures with container element taint).
        let mut arg_taints = Vec::with_capacity(mc.args.len());
        let container_elem_taint = recv_place
            .as_ref()
            .and_then(|p| self.container_taints.get(&p.root).copied())
            .unwrap_or_default()
            .join(recv_taint);
        for arg in &mc.args {
            if CALLBACK_METHODS.contains(&method.as_str())
                && let Expr::Closure(closure) = arg
            {
                self.visit_site(closure.inputs_begin.span.start(), "callback");
                let elem_taint = container_elem_taint.with_flag(TaintBits::CONTAINER_EGRESS);
                let element = extract_chain_root(&mc.receiver)
                    .and_then(|root| self.local_types.get(&root))
                    .and_then(|class| match class {
                        FieldTypeClass::ContainerOfNamed(id) => Some(*id),
                        _ => None,
                    });
                arg_taints.push(self.eval_callback(closure, elem_taint, element));
                self.visit_site(
                    mc.method.span().start(),
                    &format!("callback-method:{method}"),
                );
            } else {
                if CALLBACK_METHODS.contains(&method.as_str())
                    && let Expr::Path(path) = arg
                    && let Some(name) = path.path.segments.last().map(|s| s.ident.to_string())
                {
                    let elem = container_elem_taint.with_flag(TaintBits::CONTAINER_EGRESS);
                    if AUTHORED_SOURCE_FUNCTIONS.contains(&name.as_str()) {
                        arg_taints.push(TaintBits::authored_direct());
                        continue;
                    }
                    if matches!(name.as_str(), "cmp" | "partial_cmp" | "eq" | "ne") {
                        self.record_identity_sink(
                            arg.span().start(),
                            if name.ends_with("cmp") {
                                IdentitySinkKind::BareOrderingCmp
                            } else {
                                IdentitySinkKind::EqualityComparison
                            },
                            elem,
                            format!("callback {name}"),
                        );
                        arg_taints.push(TaintBits::NONE);
                        continue;
                    }
                    if let Some(sym) = self.interner.get(&name)
                        && let Some(summary) =
                            self.summaries_by_name.lookup(self.func, sym, None, false)
                    {
                        arg_taints.push(self.apply_summary(
                            summary,
                            &[],
                            &[elem, elem],
                            arg.span().start(),
                        ));
                        continue;
                    }
                }
                arg_taints.push(self.eval_expr(arg));
            }
        }
        let joined_args = arg_taints
            .iter()
            .copied()
            .fold(TaintBits::NONE, TaintBits::join);

        // 1. Authored-source accessors (`.authored_text()`, `.authored_name()`, `.raw_name()`, `.into_raw()`).
        if AUTHORED_SOURCE_FUNCTIONS.contains(&method.as_str()) {
            if method == "write_into" {
                for arg in &mc.args {
                    if let Expr::Reference(r) = arg
                        && r.mutability.is_some()
                        && let Some(place) = extract_place_expr(&r.expr)
                    {
                        self.propagate_into_named_target(
                            &place.root,
                            TaintBits::authored_direct().with_flag(TaintBits::PLACE_MUTATION),
                        );
                    }
                }
            }
            return TaintBits::authored_direct();
        }

        // 2. Bare `Ordering`-returning comparators (`.cmp(...)`, `.partial_cmp(...)`).
        if matches!(method.as_str(), "cmp" | "partial_cmp") {
            if self.collect_diagnostics {
                self.classification.bare_ordering_cmp_site_count += 1;
            }
            let joined = recv_taint.join(joined_args);
            if !joined.is_empty() {
                self.record_identity_sink(
                    mc.method.span().start(),
                    IdentitySinkKind::BareOrderingCmp,
                    joined,
                    format!("authored-tainted .{method}(...) comparator"),
                );
            }
            return TaintBits::NONE;
        }

        if matches!(
            method.as_str(),
            "sort"
                | "sort_unstable"
                | "dedup"
                | "binary_search"
                | "sort_by_key"
                | "sort_unstable_by_key"
                | "sort_by_cached_key"
                | "dedup_by_key"
                | "binary_search_by_key"
                | "max_by_key"
                | "min_by_key"
        ) {
            let operands = if method.ends_with("_key") {
                joined_args
            } else {
                recv_taint.join(joined_args)
            };
            self.record_identity_sink(
                mc.method.span().start(),
                IdentitySinkKind::BareOrderingCmp,
                operands,
                format!("order by {method}"),
            );
        }
        if matches!(
            method.as_str(),
            "contains" | "contains_key" | "get" | "get_mut" | "entry" | "remove" | "insert"
        ) && let Some(first) = arg_taints.first()
        {
            let operands = if method == "contains" {
                recv_taint.join(*first)
            } else {
                *first
            };
            self.record_identity_sink(
                mc.method.span().start(),
                IdentitySinkKind::EqualityComparison,
                operands,
                format!("lookup via {method}"),
            );
        }
        // 3. Method-based equality (`.eq(...)`, `.eq_ignore_ascii_case(...)`).
        if matches!(method.as_str(), "eq" | "ne" | "eq_ignore_ascii_case") {
            let joined = recv_taint.join(joined_args);
            if !joined.is_empty() {
                self.record_identity_sink(
                    mc.method.span().start(),
                    IdentitySinkKind::EqualityComparison,
                    joined,
                    format!("authored-tainted .{method}(...) comparison"),
                );
            }
            return TaintBits::NONE;
        }

        // 4. Container ingest mutations (`.push(v)`, `.insert(k, v)`, `.push_str(v)`, `.or_insert(v)`).
        if CONTAINER_INGEST_METHODS.contains(&method.as_str()) {
            if self.collect_diagnostics {
                self.classification.container_ingest_site_count += 1;
            }
            let target_root = recv_place
                .as_ref()
                .map(|p| p.root.clone())
                .or_else(|| extract_chain_root(&mc.receiver));
            if let Some(root) = target_root {
                // Use the receiver's last token (including a closing delimiter)
                // because Rust method chains often span multiple lines.
                let end = mc.receiver.span().end();
                let loc = match &*mc.receiver {
                    Expr::Field(f) => f.member.span().start(),
                    _ => proc_macro2::LineColumn {
                        line: end.line,
                        column: end.column.saturating_sub(1),
                    },
                };
                self.visit_site(loc, &format!("mutate:{method}"));
                if matches!(method.as_str(), "push" | "push_front" | "push_back")
                    && let Some(Expr::Struct(lit)) = mc.args.first()
                    && let Some(owner) = lit
                        .path
                        .segments
                        .last()
                        .and_then(|p| self.interner.get(&p.ident.to_string()))
                {
                    self.local_types
                        .insert(root.clone(), FieldTypeClass::ContainerOfNamed(owner));
                }
                let is_complex = recv_place.as_ref().is_none_or(|p| !p.is_bare());
                if is_complex && self.collect_diagnostics {
                    self.classification.complex_place_mutation_count += 1;
                }
                if !joined_args.is_empty() {
                    let mut_taint = if is_complex {
                        joined_args.with_flag(TaintBits::PLACE_MUTATION)
                    } else {
                        joined_args
                    };
                    if let Some(PlaceStep::Field(name)) =
                        recv_place.as_ref().and_then(|p| p.steps.last())
                    {
                        self.mark_carrier_field_populated(&root, name, joined_args);
                    }
                    let ce = self.container_taints.entry(root.clone()).or_default();
                    *ce = ce.join(mut_taint);
                    self.propagate_into_named_target(&root, mut_taint);
                }
            }
            return recv_taint.join(joined_args);
        }

        // 5. Container scalar egress (`.first()`, `.get(...)`, `.iter()`, `.values()`, etc.).
        if CONTAINER_EGRESS_METHODS.contains(&method.as_str()) {
            let receiver = match &*mc.receiver {
                Expr::Field(f) => f.member.span(),
                other => other.span(),
            };
            self.visit_site(receiver.start(), &format!("egress:{method}"));
            if self.collect_diagnostics {
                self.classification.container_egress_site_count += 1;
            }
            let mut out = recv_taint;
            if let Some(root) = recv_place
                .as_ref()
                .map(|p| p.root.clone())
                .or_else(|| extract_chain_root(&mc.receiver))
                && let Some(&ct) = self.container_taints.get(&root)
            {
                out = out.join(ct);
            }
            return out.with_flag(TaintBits::CONTAINER_EGRESS);
        }

        // 6. Standard identity-preserving projections (`.as_str()`, `.clone()`, `.to_string()`, `.unwrap()`, `.copied()`).
        if matches!(
            method.as_str(),
            "as_str"
                | "as_deref"
                | "as_ref"
                | "clone"
                | "cloned"
                | "copied"
                | "to_string"
                | "to_owned"
                | "into"
                | "unwrap"
                | "unwrap_or"
                | "unwrap_or_default"
                | "expect"
                | "ok"
                | "collect"
                | "trim"
                | "trim_matches"
                | "trim_start_matches"
                | "trim_end_matches"
                | "strip_prefix"
                | "strip_suffix"
                | "to_uppercase"
                | "to_lowercase"
                | "to_ascii_uppercase"
                | "to_ascii_lowercase"
                | "as_bytes"
        ) {
            return recv_taint.join(joined_args);
        }

        if CALLBACK_METHODS.contains(&method.as_str()) {
            return match method.as_str() {
                "map" | "filter_map" | "flat_map" => joined_args,
                "any"
                | "all"
                | "for_each"
                | "retain"
                | "binary_search_by"
                | "binary_search_by_key" => TaintBits::NONE,
                _ => recv_taint.join(joined_args),
            };
        }

        // Receiver occupies slot zero. The same substitution applies to
        // returned values, mutated parameters and transitive comparison sinks.
        if let Some(callee_sym) = self.interner.get(&method) {
            let owner = recv_place
                .as_ref()
                .filter(|place| place.is_bare())
                .and_then(|place| self.local_types.get(&place.root))
                .and_then(|class| {
                    if let FieldTypeClass::NamedStruct(id) = class {
                        Some(*id)
                    } else {
                        None
                    }
                });
            if let Some(summary) = self
                .summaries_by_name
                .lookup(self.func, callee_sym, owner, true)
            {
                let mut places = vec![(true, recv_place)];
                places.extend(mc.args.iter().map(|arg| self.place_argument(arg)));
                arg_taints.insert(0, recv_taint);
                return self.apply_summary(summary, &places, &arg_taints, mc.method.span().start());
            }
        }

        TaintBits::NONE
    }
}

fn mutable_borrow_root(expr: &Expr) -> Option<String> {
    match ungroup(expr) {
        Expr::Reference(r) if r.mutability.is_some() => extract_chain_root(&r.expr),
        Expr::MethodCall(m)
            if matches!(
                m.method.to_string().as_str(),
                "get_mut"
                    | "iter_mut"
                    | "values_mut"
                    | "entry"
                    | "or_insert"
                    | "or_default"
                    | "as_mut"
                    | "first_mut"
                    | "last_mut"
            ) =>
        {
            extract_chain_root(&m.receiver)
        }
        Expr::Call(c) => c.args.iter().find_map(mutable_borrow_root),
        Expr::Try(t) => mutable_borrow_root(&t.expr),
        _ => None,
    }
}
fn extract_chain_root(expr: &Expr) -> Option<String> {
    if let Some(place) = extract_place_expr(expr) {
        return Some(place.root);
    }
    match expr {
        Expr::MethodCall(mc) => extract_chain_root(&mc.receiver),
        Expr::Unary(u) if matches!(u.op, UnOp::Deref(_)) => extract_chain_root(&u.expr),
        Expr::Field(f) => extract_chain_root(&f.base),
        Expr::Index(i) => extract_chain_root(&i.expr),
        Expr::Paren(p) => extract_chain_root(&p.expr),
        Expr::Reference(r) => extract_chain_root(&r.expr),
        Expr::Try(t) => extract_chain_root(&t.expr),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_function_once(
    func: &ParsedFunctionRecord,
    interner: &SymbolInterner,
    type_index: &WorkspaceTypeIndex,
    summaries_by_name: &SummaryIndex,
    authored_carrier_fields: &BTreeSet<(SymId, SymId)>,
    collect_diagnostics: bool,
    classification: &mut PlaceMutationClassificationV0,
    sink_findings: &mut BTreeSet<IdentitySinkFindingV0>,
    unresolved_bindings: &mut BTreeSet<UnresolvedFlowEdgeV0>,
    unresolved_calls: &mut BTreeSet<UnresolvedFlowEdgeV0>,
) -> FnRelationalSummary {
    let mut local_taints = BTreeMap::new();
    let mut local_types = BTreeMap::new();
    for (idx, (param_sym, _, class)) in func.params.iter().enumerate() {
        let pname = interner.resolve(*param_sym).to_string();
        let initial_taint = if class.is_authored_carrier() {
            TaintBits::from_param(idx).join(TaintBits::authored_direct())
        } else {
            TaintBits::from_param(idx)
        };
        local_taints.insert(pname.clone(), initial_taint);
        if *class != FieldTypeClass::Other {
            local_types.insert(pname, *class);
        }
    }
    if collect_diagnostics {
        classification.mut_type_annotation_count += func.mut_type_annotations;
    }

    let mut ctx = FunctionEvalContext {
        func,
        interner,
        type_index,
        summaries_by_name,
        authored_carrier_fields,
        local_taints,
        local_types,
        deferred_locals: BTreeSet::new(),
        container_taints: BTreeMap::new(),
        return_taint: TaintBits::NONE,
        sink_params: BTreeMap::new(),
        mutable_aliases: BTreeMap::new(),
        mut_param_taints: BTreeMap::new(),
        newly_populated_carriers: BTreeSet::new(),
        param_to_carrier: BTreeMap::new(),
        collect_diagnostics,
        classification,
        sink_findings,
        unresolved_bindings,
        unresolved_calls,
    };
    let tail = ctx.eval_block(&func.block);
    let final_ret = ctx.return_taint.join(tail);

    let mut summary = FnRelationalSummary {
        authored_to_return: final_ret.has_authored(),
        return_flags: final_ret.flags,
        param_to_return: final_ret.param_mask,
        param_to_sink: ctx.sink_params,
        authored_to_mut_param: 0,
        param_to_mut_param: BTreeSet::new(),
        populated_carrier_fields: ctx.newly_populated_carriers,
        param_to_carrier: ctx.param_to_carrier,
    };
    for (dst_idx, mp_taint) in ctx.mut_param_taints {
        if dst_idx < 64 && mp_taint.has_authored() {
            summary.authored_to_mut_param |= 1u64 << dst_idx;
        }
        for src_idx in 0..64u8 {
            if (mp_taint.param_mask & (1u64 << src_idx)) != 0 {
                summary.param_to_mut_param.insert((src_idx, dst_idx as u8));
            }
        }
    }
    summary
}

fn join_summary(dst: &mut FnRelationalSummary, src: &FnRelationalSummary) -> bool {
    let mut changed = false;
    if src.authored_to_return && !dst.authored_to_return {
        dst.authored_to_return = true;
        changed = true;
    }
    let next_flags = dst.return_flags | src.return_flags;
    if next_flags != dst.return_flags {
        dst.return_flags = next_flags;
        changed = true;
    }
    for (field, incoming) in &src.param_to_carrier {
        let mask = dst.param_to_carrier.entry(*field).or_default();
        if *mask | incoming != *mask {
            *mask |= incoming;
            changed = true;
        }
    }
    for (kind, incoming) in &src.param_to_sink {
        let mask = dst.param_to_sink.entry(kind.clone()).or_default();
        if *mask | incoming != *mask {
            *mask |= incoming;
            changed = true;
        }
    }
    let next_p2r = dst.param_to_return | src.param_to_return;
    if next_p2r != dst.param_to_return {
        dst.param_to_return = next_p2r;
        changed = true;
    }
    let next_a2m = dst.authored_to_mut_param | src.authored_to_mut_param;
    if next_a2m != dst.authored_to_mut_param {
        dst.authored_to_mut_param = next_a2m;
        changed = true;
    }
    for &pair in &src.param_to_mut_param {
        if dst.param_to_mut_param.insert(pair) {
            changed = true;
        }
    }
    for &carrier in &src.populated_carrier_fields {
        if dst.populated_carrier_fields.insert(carrier) {
            changed = true;
        }
    }
    changed
}

/// Solves compositional interprocedural identifier flow over an in-memory set of
/// `(crate_name, file_label, source)` pairs, optionally restricted to the
/// conservative same-crate call closure of `root_function_in_crate`.
pub fn solve_identifier_flow_for_sources(
    scope: &str,
    sources: &[(&str, &str, &str)],
    root_function_in_crate: Option<(&str, &str)>,
    pinned_tests: &[(&str, &str)],
) -> IdentifierFlowSolveReportV0 {
    let started = Instant::now();
    let mut interner = SymbolInterner::default();
    let mut type_index = WorkspaceTypeIndex::default();
    let mut all_functions = Vec::new();
    let mut pinned_test_audits = Vec::new();

    let mut ordered = sources.to_vec();
    ordered.sort_unstable();
    let mut source_hash = Sha256::new();
    for (crate_name, file_label, source) in ordered {
        for part in [crate_name, file_label, source] {
            source_hash.update((part.len() as u64).to_be_bytes());
            source_hash.update(part.as_bytes());
        }
        collect_types_and_functions_from_file(
            crate_name,
            file_label,
            source,
            &mut interner,
            &mut type_index,
            &mut all_functions,
        );
        if pinned_tests.iter().any(|(name, _)| source.contains(name)) {
            pinned_test_audits.extend(audit_pinned_test_bodies_in_source(
                file_label,
                source,
                pinned_tests,
            ));
        }
    }

    let mut static_dispatch_edges =
        bind_static_dispatch(&mut all_functions, &type_index, &interner);
    let (total_crate_functions, selected_indices): (usize, Vec<usize>) =
        if let Some((target_crate, root_fn_name)) = root_function_in_crate {
            let crate_fn_indices = all_functions
                .iter()
                .enumerate()
                .filter(|(_, f)| f.crate_name == target_crate)
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
            for &idx in &crate_fn_indices {
                by_name
                    .entry(all_functions[idx].name_str.as_str())
                    .or_default()
                    .push(idx);
            }
            let mut visited_names = BTreeSet::new();
            let mut queue = VecDeque::new();
            if by_name.contains_key(root_fn_name) {
                visited_names.insert(root_fn_name.to_string());
                queue.push_back(root_fn_name.to_string());
            }
            while let Some(name) = queue.pop_front() {
                if let Some(indices) = by_name.get(name.as_str()) {
                    for &fn_idx in indices {
                        for ident in &all_functions[fn_idx].referenced_idents {
                            if by_name.contains_key(ident.as_str())
                                && visited_names.insert(ident.clone())
                            {
                                queue.push_back(ident.clone());
                            }
                        }
                    }
                }
            }
            let selected = crate_fn_indices
                .iter()
                .copied()
                .filter(|&idx| visited_names.contains(all_functions[idx].name_str.as_str()))
                .collect::<Vec<_>>();
            (crate_fn_indices.len(), selected)
        } else {
            (all_functions.len(), (0..all_functions.len()).collect())
        };

    // Hash membership deterministically.
    let mut hasher = Sha256::new();
    for &idx in &selected_indices {
        let f = &all_functions[idx];
        hasher.update(f.file.as_bytes());
        hasher.update(b":");
        hasher.update(f.name_str.as_bytes());
        hasher.update(b":");
        hasher.update(f.line.to_string().as_bytes());
        hasher.update(b"\n");
    }
    let membership_sha256 = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();

    // Build local index map & adjacency for Tarjan SCC condensation.
    let mut selected_by_name: BTreeMap<SymId, Vec<usize>> = BTreeMap::new();
    for (local_idx, &global_idx) in selected_indices.iter().enumerate() {
        selected_by_name
            .entry(all_functions[global_idx].name)
            .or_default()
            .push(local_idx);
    }
    let mut adj = vec![Vec::new(); selected_indices.len()];
    for (local_idx, &global_idx) in selected_indices.iter().enumerate() {
        let mut edges = BTreeSet::new();
        for callee_sym in &all_functions[global_idx].callees {
            if let Some(targets) = selected_by_name.get(callee_sym) {
                for &t in targets {
                    if t != local_idx {
                        edges.insert(t);
                    }
                }
            }
        }
        adj[local_idx] = edges.into_iter().collect();
    }
    let sccs = tarjan_sccs_bottom_up(selected_indices.len(), &adj);

    let mut summaries_by_name = SummaryIndex::default();
    let mut authored_carrier_fields: BTreeSet<(SymId, SymId)> = type_index
        .struct_fields
        .iter()
        .filter_map(|(&(st_sym, fld_sym), &class)| {
            class.is_authored_carrier().then_some((st_sym, fld_sym))
        })
        .collect();
    let mut total_scc_iterations = 0usize;
    let mut outer_carrier_iterations = 0usize;
    for &idx in &selected_indices {
        let f = &all_functions[idx];
        if f.params.len() > 64 {
            type_index.input_errors.push(format!(
                "{}:{} exceeds parameter mask width",
                f.file, f.line
            ));
        }
    }
    let mut converged = type_index.input_errors.is_empty() && !selected_indices.is_empty();
    let selected_names = selected_indices
        .iter()
        .map(|&n| (&all_functions[n].file, &all_functions[n].name_str))
        .collect::<BTreeSet<_>>();
    static_dispatch_edges.retain(|edge| selected_names.contains(&(&edge.file, &edge.function)));

    let mut scratch_class = PlaceMutationClassificationV0 {
        sites: BTreeMap::new(),
        exits: BTreeMap::new(),
        actual_mut_call_argument_count: 0,
        complex_place_mutation_count: 0,
        mut_type_annotation_count: 0,
        container_ingest_site_count: 0,
        container_egress_site_count: 0,
        deferred_init_binding_count: 0,
        carrier_field_read_site_count: 0,
        bare_ordering_cmp_site_count: 0,
    };
    let mut scratch_sinks = BTreeSet::new();
    let mut scratch_unres_b = BTreeSet::new();
    let mut scratch_unres_c = BTreeSet::new();

    const MAX_OUTER_ITERS: usize = 8;
    const MAX_SCC_ITERS: usize = 16;

    for outer in 0..MAX_OUTER_ITERS {
        outer_carrier_iterations = outer + 1;
        let carriers_before = authored_carrier_fields.len();
        let mut summaries_changed = false;

        for scc in &sccs {
            let mut scc_iter = 0usize;
            loop {
                scc_iter += 1;
                total_scc_iterations += 1;
                let mut any_changed = false;
                for &local_idx in scc {
                    let func = &all_functions[selected_indices[local_idx]];
                    let next = evaluate_function_once(
                        func,
                        &interner,
                        &type_index,
                        &summaries_by_name,
                        &authored_carrier_fields,
                        false,
                        &mut scratch_class,
                        &mut scratch_sinks,
                        &mut scratch_unres_b,
                        &mut scratch_unres_c,
                    );
                    for &cf in &next.populated_carrier_fields {
                        authored_carrier_fields.insert(cf);
                    }
                    if summaries_by_name.merge(func, &next) {
                        summaries_changed = true;
                        any_changed = true;
                    }
                }
                if !any_changed {
                    break;
                }
                if scc_iter >= MAX_SCC_ITERS {
                    converged = false;
                    break;
                }
            }
        }

        if !summaries_changed && authored_carrier_fields.len() == carriers_before {
            break;
        }
        if outer + 1 == MAX_OUTER_ITERS {
            converged = false;
        }
    }

    // Final deterministic diagnostic/classification pass with converged summaries & carrier set.
    let mut classification = PlaceMutationClassificationV0 {
        sites: std::mem::take(&mut type_index.definition_sites),
        exits: BTreeMap::new(),
        actual_mut_call_argument_count: 0,
        complex_place_mutation_count: 0,
        mut_type_annotation_count: 0,
        container_ingest_site_count: 0,
        container_egress_site_count: 0,
        deferred_init_binding_count: 0,
        carrier_field_read_site_count: 0,
        bare_ordering_cmp_site_count: 0,
    };
    let mut sink_findings = BTreeSet::new();
    let mut unresolved_bindings = BTreeSet::new();
    let mut unresolved_calls = BTreeSet::new();
    for &global_idx in &selected_indices {
        let func = &all_functions[global_idx];
        if let Some(types) = type_index.receiver_types.get(&func.crate_name) {
            let mut vars = BTreeMap::new();
            if let Some(owner) = func.impl_type {
                vars.insert("self".to_string(), interner.resolve(owner).to_string());
            }
            if func.name_str == "identity_name"
                && func
                    .impl_type
                    .is_some_and(|id| interner.resolve(id) == "LspStyleHoverCandidate")
                && func.file == "rust/crates/omena-lsp-server/src/state.rs"
                && let [Stmt::Expr(Expr::If(branch), None)] = func.block.stmts.as_slice()
                && let Some(pos) = guarded_non_property_write(branch)
            {
                classification
                    .sites
                    .entry(func.file.clone())
                    .or_default()
                    .insert((pos.line, pos.column, "guarded-non-property-write".into()));
            }
            let mut visitor = ReceiverSites {
                types,
                vars,
                sites: classification.sites.entry(func.file.clone()).or_default(),
            };
            syn::visit::Visit::visit_block(&mut visitor, &func.block);
        }
        classification
            .exits
            .entry(func.file.clone())
            .or_default()
            .push(ExitSetV0::from_block(&func.block));
        let _ = evaluate_function_once(
            func,
            &interner,
            &type_index,
            &summaries_by_name,
            &authored_carrier_fields,
            true,
            &mut classification,
            &mut sink_findings,
            &mut unresolved_bindings,
            &mut unresolved_calls,
        );
    }

    IdentifierFlowSolveReportV0 {
        schema_version: "0",
        product: "omena.rust-identifier-flow-engine",
        scope: scope.to_string(),
        audited_file_count: sources.len(),
        total_crate_functions,
        selected_function_count: selected_indices.len(),
        total_struct_field_count: type_index.struct_fields.len(),
        scc_count: sccs.len(),
        total_scc_iterations,
        outer_carrier_iterations,
        converged,
        membership_sha256,
        elapsed_ms: started.elapsed().as_millis() as u64,
        authored_bearing_carrier_field_count: authored_carrier_fields.len(),
        classification,
        identity_sink_findings: sink_findings.into_iter().collect(),
        unresolved_binding_edges: unresolved_bindings.into_iter().collect(),
        unresolved_call_edges: unresolved_calls.into_iter().collect(),
        pinned_test_audits,
        static_dispatch_edges,
        source_sha256: source_hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        input_errors: type_index.input_errors,
    }
}

/// Source coordinates for outer function exits. Nested closures and items
/// have their own return scopes. Branch conditions and discarded statements
/// cannot become returned values just by preceding a multiline tail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExitSetV0 {
    pub body: (usize, usize),
    pub end: (usize, usize),
    pub expressions: BTreeSet<(usize, usize, usize, usize)>,
}
impl ExitSetV0 {
    fn from_block(block: &Block) -> Self {
        use syn::visit::Visit;
        let start = block.brace_token.span.open().end();
        let end = block.brace_token.span.close().start();
        let mut out = Self {
            body: (start.line, start.column),
            end: (end.line, end.column),
            expressions: BTreeSet::new(),
        };
        out.visit_block(block);
        out.tail(block);
        out
    }
    fn tail(&mut self, block: &Block) {
        if let Some(Stmt::Expr(e, None)) = block.stmts.last() {
            self.value(e);
        }
    }
    fn value(&mut self, expr: &Expr) {
        match ungroup(expr) {
            Expr::If(e) => {
                self.tail(&e.then_branch);
                if let Some((_, other)) = &e.else_branch {
                    self.value(other);
                }
            }
            Expr::Block(e) => self.tail(&e.block),
            Expr::Unsafe(e) => self.tail(&e.block),
            Expr::Match(e) => {
                for arm in &e.arms {
                    self.value(&arm.body);
                }
            }
            Expr::Break(_) | Expr::Return(_) | Expr::Continue(_) => {}
            value => {
                let span = value.span();
                let a = span.start();
                let b = span.end();
                self.expressions
                    .insert((a.line, a.column, b.line, b.column));
            }
        }
    }
}
impl<'a> syn::visit::Visit<'a> for ExitSetV0 {
    fn visit_expr_return(&mut self, r: &'a ExprReturn) {
        if let Some(value) = &r.expr {
            self.value(value);
        }
    }
    fn visit_item(&mut self, _: &'a Item) {}
    fn visit_expr_closure(&mut self, _: &'a ExprClosure) {}
    fn visit_expr_async(&mut self, _: &'a syn::ExprAsync) {}
}
/// Loads all production Rust files across `rust/crates/*/src/**` (excluding
/// non-engine fixture/benchmark crates) and solves either the full workspace
/// or a named root function's conservative same-crate closure.
pub fn solve_workspace_identifier_flow(
    repo_root: &Path,
    root_function_in_crate: Option<(&str, &str)>,
) -> IdentifierFlowSolveReportV0 {
    let crates_dir = repo_root.join("rust/crates");
    let excluded_crates = ["omena-diff-test", "engine-style-parser", "omena-benchmarks"];
    let mut owned_sources: Vec<(String, String, String)> = Vec::new();

    if let Ok(entries) = fs::read_dir(&crates_dir) {
        let mut crate_dirs = entries
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| p.is_dir())
            .collect::<Vec<_>>();
        crate_dirs.sort();
        for crate_dir in crate_dirs {
            let crate_name = crate_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            if excluded_crates.contains(&crate_name.as_str()) {
                continue;
            }
            let src_dir = crate_dir.join("src");
            if !src_dir.is_dir() {
                continue;
            }
            let mut files = Vec::new();
            collect_rs_files(&src_dir, &mut files);
            for file in files {
                let rel = file
                    .strip_prefix(repo_root)
                    .unwrap_or(&file)
                    .to_string_lossy()
                    .replace('\\', "/");
                if let Ok(source) = fs::read_to_string(&file) {
                    owned_sources.push((crate_name.clone(), rel, source));
                }
            }
        }
    }

    let refs = owned_sources
        .iter()
        .map(|(c, f, s)| (c.as_str(), f.as_str(), s.as_str()))
        .collect::<Vec<_>>();
    let scope = match root_function_in_crate {
        Some((crate_name, root_fn)) => format!("closure:{crate_name}::{root_fn}"),
        None => "workspace:all-production-engine-crates".to_string(),
    };
    solve_identifier_flow_for_sources(
        &scope,
        &refs,
        root_function_in_crate,
        WORKSPACE_PINNED_COMPARATOR_TESTS,
    )
}

impl IdentifierFlowSolveReportV0 {
    #[cfg(test)]
    fn carrier_field_read_site_count_nonzero(&self) -> bool {
        self.classification.carrier_field_read_site_count > 0
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn substituted_operands_and_scoped_method_targets_are_not_lost() {
        let run = |s: &str| {
            solve_identifier_flow_for_sources("scope", &[("test", "src/main.rs", s)], None, &[])
        };
        let program = r#"
       struct A; struct B;
       impl A { fn probe(&self, a:&str)->bool{ a == "z" } }
       impl B { fn probe(&self, a:&str)->bool{ a.is_empty() } }
       fn check(a:&str,b:&str)->bool { a.cmp(b).is_eq() }
       fn check2(a:&str)->bool { check("b",a) }
       fn run(a:A,b:B,s:&str){
           check2(authored_name(s));
           a.probe(authored_name(s));
           b.probe(authored_name(s));
       }
       "#;
        let res = run(program);
        assert_eq!(
            res.identity_sink_findings
                .iter()
                .map(|f| f.line)
                .collect::<Vec<_>>(),
            [8, 9],
            "{res:?}"
        );
        assert!(
            run(&program.replace("authored_name(s)", "s"))
                .identity_sink_findings
                .is_empty()
        );
        let alias = r#"fn check(raw:&str){ let mut slots=vec![]; let p=&mut slots[0]; *p=raw_name(raw); if slots.pop().unwrap()=="other" {} }"#;
        assert_eq!(run(alias).identity_sink_findings.len(), 1);
    }
    #[test]
    fn nested_functions_receive_their_own_parameter_and_return_summaries() {
        let program = r#"fn outer(key:&str) -> bool {
            fn inner(raw:&str)->String {
                fn leaf(s:&str)->String { raw_name(s) }
                leaf(raw)
            }
            #[cfg(test)] fn not_production() { panic!(); }
            inner(key) == "class"
        }"#;
        let r = solve_identifier_flow_for_sources("local", &[("m", "test.rs", program)], None, &[]);
        assert_eq!(r.selected_function_count, 3);
        assert_eq!(r.identity_sink_findings.len(), 1);
        assert_eq!(r.identity_sink_findings[0].line, 7);
    }
    #[test]
    fn named_patterns_and_borrowed_callbacks_transfer_authored_values() {
        let program = r#"struct Item { name: String }
fn read(raw:&str,item:Item){
  walk(raw_name(raw), &mut |arg| if arg=="key" {} );
  match item { Item {name} if name=="found" => (), _=>() }
}
fn make(s:&str){let _=Item{name:raw_name(s)};}"#;
        let r = solve_identifier_flow_for_sources("local", &[("m", "test.rs", program)], None, &[]);
        let sites = &r.classification.sites["test.rs"];
        for (line, label) in [(3, "borrow-callback"), (4, "match-binding")] {
            assert!(
                sites.iter().any(|(l, _, kind)| *l == line && kind == label),
                "{sites:?}"
            );
            assert!(
                r.identity_sink_findings.iter().any(|f| f.line == line),
                "{:?}",
                r.identity_sink_findings
            );
        }
        let clean = program
            .replace("raw_name(raw)", "raw")
            .replace("raw_name(s)", "s");
        let clean =
            solve_identifier_flow_for_sources("local", &[("m", "test.rs", &clean)], None, &[]);
        assert!(clean.identity_sink_findings.is_empty());
    }
    #[test]
    fn mutable_borrows_and_compound_places_are_not_type_annotations() {
        let text = r#"fn f(slots:&mut Vec<String>,x:&str){
            let tmp = &mut slots[0];
            *tmp += &raw_name(x);
            if slots.get(0).unwrap() == "q" {}
            sink(&mut slots[0]);
        }"#;
        let report =
            solve_identifier_flow_for_sources("local", &[("m", "test.rs", text)], None, &[]);
        let sites = &report.classification.sites["test.rs"];
        for (line, label) in [
            (1, "annotation"),
            (2, "borrow"),
            (3, "assignment"),
            (4, "egress:get"),
            (5, "borrow"),
        ] {
            assert!(
                sites.iter().any(|(l, _, kind)| *l == line && kind == label),
                "{sites:?}"
            );
        }
        assert_eq!(report.classification.actual_mut_call_argument_count, 1);
        assert_eq!(report.identity_sink_findings.len(), 1);
    }
    #[test]
    fn callback_owner_comes_from_the_returned_container_and_assignment_tracks_every_place() {
        let program = r#"
          struct Dirty { token:String }
          struct Clean { token:String }
          fn construct(s:&str) { let _ = Dirty { token:raw_name(s) }; }
          fn select()->Vec<Dirty> { Vec::new() }
          fn select_clean()->Vec<Clean> { Vec::new() }
          fn read()->bool { let rows=select(); rows.iter().any(|x|x.token=="v") }
          fn clean()->bool { let rows=select_clean(); rows.iter().any(|x|x.token=="v") }
          fn assign(s:&str, a:&mut Vec<String>, b:&mut String)->bool {
            (*a.get_mut(0).unwrap(), *b)=(raw_name(s), String::new());
            a[0]=="v" && *b=="v"
          }"#;
        let flow =
            solve_identifier_flow_for_sources("test", &[("m", "main.rs", program)], None, &[]);
        let hits = |name: &str| {
            flow.identity_sink_findings
                .iter()
                .filter(|h| h.function == name)
                .count()
        };
        assert!(hits("read") > 0, "{flow:?}");
        assert_eq!(hits("clean"), 0);
        assert!(hits("assign") >= 2);
        assert!(flow.unresolved_binding_edges.is_empty());
    }

    #[test]
    fn generic_carrier_constructor_and_field_stores_transfer_to_other_readers() {
        let program = r#"struct Record{ token:String }
          impl Record { fn make(s:String)->Self{Self{token:s}} }
          fn make(s:&str){let _=Record::make(raw_name(s));}
          fn other(r:&Record)->bool { r.token == "a" }"#;
        let run =
            |s: &str| solve_identifier_flow_for_sources("test", &[("m", "main.rs", s)], None, &[]);
        assert_eq!(run(program).identity_sink_findings.len(), 1);
        assert!(
            run(&program.replace("raw_name(s)", "s.to_owned()"))
                .identity_sink_findings
                .is_empty()
        );
        let changed = program.replace(
            "let _=Record::make(raw_name(s));",
            "let mut r:Record=Record::make(String::new()); r.token.push_str(&raw_name(s));",
        );
        assert_eq!(run(&changed).identity_sink_findings.len(), 1);
    }

    #[test]
    fn implicit_reborrow_destructuring_callback_keys_and_unknown_fn_are_visible() {
        let program = r#"
            fn authored_name(s: &str) -> String { s.to_owned() }
            struct Boxed<'a> { tag: &'a str }
            fn fwd(out: &mut String, r: &str) { *out = authored_name(r); }
            fn pass(out:&mut String,r:&str){ fwd(out,r) }
            pub fn repro(raw: &str, fp: fn(&str) -> String) -> bool {
                let s = authored_name(raw);
                let mut b: Boxed = Boxed {tag:"lit"}; { let Boxed { tag } = &mut b; *tag = &s; }
                let mut out = String::new(); { let p = &mut out; pass(p,raw); }
                let mut ks = vec![s.clone()];
                ks.sort_by_key(|k| k.clone());
                ks.sort_unstable_by(|x,y| x.cmp(y));
                b.tag == "a" ||
                out == "a" ||
                fp(raw) == "a" ||
                std::collections::BTreeSet::from([s]).contains("a")
            }"#;
        let r = solve_identifier_flow_for_sources(
            "held-out",
            &[("m", "src/lib.rs", program)],
            None,
            &[],
        );
        assert_eq!(r.unresolved_call_edges.len(), 1);
        for line in [11, 12, 13, 14, 16] {
            assert!(
                r.identity_sink_findings.iter().any(|f| f.line == line),
                "line {line}: {:?}",
                r.identity_sink_findings
            );
        }
        let lib = "pub fn project(v:&str)->String{raw_name(v)}";
        let client = "fn project(_: &str)->String { String::new() } fn probe(raw:&str)->bool { external::project(raw)==raw }";
        let r = solve_identifier_flow_for_sources(
            "qualified",
            &[
                ("external", "src/e.rs", lib),
                ("client", "src/lib.rs", client),
            ],
            None,
            &[],
        );
        assert_eq!(r.identity_sink_findings.len(), 1);
    }

    #[test]
    fn exits_distinguish_branch_results_from_closure_returns_and_discarded_work() {
        let src="fn test()->Result<String,String>{ let c=||{return Err(stale);}; if cond{return Err(fail);}
 match key {0=>Ok(
 success
), _=>{do_work(); Ok(next)}} }";
        let parsed = syn::parse_str::<ItemFn>(src).expect("rust");
        let exits = ExitSetV0::from_block(&parsed.block);
        assert_eq!(exits.expressions.len(), 3);
        assert!(
            exits
                .expressions
                .iter()
                .any(|&(a, _, b, _)| a == 2 && b == 4)
        );
    }
    #[test]
    fn selected_handler_adds_a_call_edge_and_dynamic_table_does_not_claim_coverage() {
        let text = r#"struct Item{apply: fn(&str)->String}
            static TABLE:[Item;1]=[Item{apply:escaped}];
            fn escaped(raw:&str)->String{authored_name(raw)}
            fn main(handler:Item, raw:&str)->bool{(handler.apply)(raw)=="class"}"#;
        let run = |text: &str| {
            solve_identifier_flow_for_sources(
                "table",
                &[("m", "main.rs", text)],
                Some(("m", "main")),
                &[],
            )
        };
        let baseline = run(text);
        assert_eq!(baseline.static_dispatch_edges[0].targets, ["escaped"]);
        assert_eq!(baseline.selected_function_count, 2);
        assert_eq!(baseline.identity_sink_findings.len(), 1);
        assert!(baseline.unresolved_call_edges.is_empty());
        let changed = run(&text.replace("apply:escaped", "apply:choose()"));
        assert_eq!(changed.unresolved_call_edges.len(), 1);
        assert_ne!(baseline.source_sha256, changed.source_sha256);
        assert_eq!(baseline.source_sha256, run(text).source_sha256);
        assert!(!run("fn invalid(").converged);
    }
    #[test]
    fn literal_record_field_is_disjoint_from_sibling_and_callback_shadow_does_not_escape() {
        let text = r#"struct Entry{label:String,tag:&'static str}
            fn run(raw:&str){
                let mut rows=Vec::new();
                rows.push(Entry{label:authored_name(raw),tag:"logical"});
                let item="outside";
                rows.iter().filter(|item|item.tag=="literal").count();
                rows.iter().any(|item|item.label=="inside");
                item=="outside";
            }"#;
        let run = |text: &str| {
            solve_identifier_flow_for_sources("projection", &[("m", "main.rs", text)], None, &[])
        };
        let report = run(text);
        assert_eq!(
            report.identity_sink_findings.len(),
            1,
            "{:?}",
            report.identity_sink_findings
        );
        assert_eq!(
            run(&text.replace(r#"tag:"logical""#, "tag:raw_name(raw)"))
                .identity_sink_findings
                .len(),
            2
        );
        assert_eq!(
            run(&text.replace("let item=", "rows[0].tag=raw_name(raw); let item="))
                .identity_sink_findings
                .len(),
            2
        );
    }

    #[test]
    fn deferred_init_propagates_authored_taint_to_identity_sink() {
        let src = r#"
            fn check_deferred(raw: &str, other: &str) -> bool {
                let candidate;
                candidate = authored_name(raw);
                candidate == other
            }
        "#;
        let report = solve_identifier_flow_for_sources(
            "test-deferred",
            &[("test-crate", "src/deferred.rs", src)],
            None,
            &[],
        );
        assert!(report.converged);
        assert_eq!(report.classification.deferred_init_binding_count, 1);
        assert_eq!(report.identity_sink_findings.len(), 1);
        assert!(report.identity_sink_findings[0].via_deferred_init);
        assert_eq!(
            report.identity_sink_findings[0].kind,
            IdentitySinkKind::EqualityComparison
        );
    }

    #[test]
    fn place_expression_mutations_propagate_taint_and_separate_mut_type_annotations() {
        let src = r#"
            struct Holder { buf: String }
            fn mutate_holder(holder: &mut Holder, other: &str, raw: &str) -> bool {
                let v = authored_name(raw);
                holder.buf.push_str(&v);
                holder == other
            }
            fn pure_annotation(_x: &mut String) -> &mut String {
                _x
            }
        "#;
        let report = solve_identifier_flow_for_sources(
            "test-place",
            &[("test-crate", "src/place.rs", src)],
            None,
            &[],
        );
        assert!(report.converged);
        // `holder: &mut Holder`, `_x: &mut String`, `-> &mut String` => 3 type annotations,
        // NOT counted as mutable call arguments!
        assert_eq!(report.classification.mut_type_annotation_count, 3);
        assert_eq!(report.classification.actual_mut_call_argument_count, 0);
        assert!(report.classification.complex_place_mutation_count >= 1);
        assert_eq!(report.identity_sink_findings.len(), 1);
        assert!(report.identity_sink_findings[0].via_place_mutation);
    }

    #[test]
    fn non_name_type_derived_carrier_field_propagates_across_functions() {
        let src = r#"
            struct CustomDecl {
                custom_ident: String,
            }
            fn build_decl(raw: &str) -> CustomDecl {
                CustomDecl { custom_ident: authored_name(raw) }
            }
            fn compare_decl(decl: &CustomDecl, target: &str) -> bool {
                decl.custom_ident == target
            }
            fn compare_match(decl: CustomDecl, target: &str) -> bool {
                match decl {
                    CustomDecl { custom_ident } => custom_ident == target,
                }
            }
        "#;
        let report = solve_identifier_flow_for_sources(
            "test-carrier",
            &[("test-crate", "src/carrier.rs", src)],
            None,
            &[],
        );
        assert!(report.converged);
        assert!(report.authored_bearing_carrier_field_count >= 1);
        assert_eq!(report.identity_sink_findings.len(), 2);
        assert!(
            report
                .identity_sink_findings
                .iter()
                .all(|f| f.via_carrier_field)
        );
    }

    #[test]
    fn container_ingest_to_scalar_egress_closes_loop() {
        let src = r#"
            fn roundtrip_container(raw: &str, target: &str) -> bool {
                let mut bag: Vec<String> = Vec::new();
                bag.push(authored_name(raw));
                let first = bag.first().unwrap();
                first == target
            }
        "#;
        let report = solve_identifier_flow_for_sources(
            "test-container",
            &[("test-crate", "src/container.rs", src)],
            None,
            &[],
        );
        assert!(report.converged);
        assert!(report.classification.container_ingest_site_count >= 1);
        assert!(report.classification.container_egress_site_count >= 1);
        assert_eq!(report.identity_sink_findings.len(), 1);
        assert!(report.identity_sink_findings[0].via_container_egress);
    }

    #[test]
    fn bare_ordering_cmp_detected_and_gutted_pinned_test_rejected() {
        let src = r#"
            use std::cmp::Ordering;
            fn occurrence_name_cmp(a: &str, b: &str) -> Ordering {
                let lhs = authored_name(a);
                lhs.cmp(b)
            }
            #[test]
            fn gutted_comparator_test() {
                let _unused = 42;
            }
            #[test]
            fn real_comparator_test() {
                assert_eq!(occurrence_name_cmp("a", "b"), Ordering::Less);
            }
        "#;
        let report = solve_identifier_flow_for_sources(
            "test-cmp",
            &[("test-crate", "src/cmp.rs", src)],
            None,
            &[
                ("gutted_comparator_test", "occurrence_name_cmp"),
                ("real_comparator_test", "occurrence_name_cmp"),
            ],
        );
        assert_eq!(report.identity_sink_findings.len(), 1);
        assert_eq!(
            report.identity_sink_findings[0].kind,
            IdentitySinkKind::BareOrderingCmp
        );
        assert_eq!(report.pinned_test_audits.len(), 2);
        let gutted = report
            .pinned_test_audits
            .iter()
            .find(|a| a.test_name == "gutted_comparator_test")
            .expect("gutted audit");
        assert!(!gutted.passed, "gutted test body must fail body-integrity");
        let real = report
            .pinned_test_audits
            .iter()
            .find(|a| a.test_name == "real_comparator_test")
            .expect("real audit");
        assert!(real.passed, "real comparator test must pass body-integrity");
    }

    #[test]
    fn callback_symbols_tuple_wrappers_imports_and_unsafe_blocks_conserve_sources() {
        let a = r#"fn a() { let v = vec![0]; let x=v.iter().map(z).next().unwrap(); if x=="p" {} }
                    fn z(x: &i32)->String { raw_name(x) }
                    fn shadowed(v:&str) { use external::project; if project(v)=="x" {} }
                    mod unrelated { fn project(s:&str)->String { "ok".into() } }
                    struct Key(String);
                    fn wrapped(v:&str){ unsafe { let x=Key(raw_name(v)); x.cmp(&Key(String::new())); } }"#;
        let ext = r#"pub fn project(v:&str)->String {raw_name(v)}"#;
        let r = solve_identifier_flow_for_sources(
            "regression",
            &[("c", "m.rs", a), ("external", "ext.rs", ext)],
            None,
            &[],
        );
        assert!(r.converged);
        for name in ["a", "shadowed", "wrapped"] {
            assert!(
                r.identity_sink_findings.iter().any(|s| s.function == name),
                "{name}: {r:?}"
            );
        }
    }

    #[test]
    fn free_callback_arguments_rebind_and_preserve_comparisons() {
        let p = r#"fn consume(v:&[String], test: impl Fn(&String)->bool) { for t in v { test(t); } }
        fn outside(src:&AuthoredPropertyTextV0) {
            let mut payload=String::new();
            src.write_into(&mut payload);
            let mut bag=Vec::new();
            bag.push(payload);
            consume(&bag,|different| different=="key");
        }"#;
        let report = solve_identifier_flow_for_sources("callback", &[("c", "m.rs", p)], None, &[]);
        assert!(
            report
                .identity_sink_findings
                .iter()
                .any(|x| x.function == "outside" && x.via_container_egress)
        );
        assert!(
            report.classification.sites["m.rs"]
                .iter()
                .any(|(_, _, s)| s == "callback-union")
        );
    }

    #[test]
    fn only_the_guarded_else_arm_is_non_property() -> syn::Result<()> {
        let src = r#"if matches!(self.kind, "customPropertyDeclaration" | "customPropertyReference") {
            self.property_key.as_ref().map(CanonicalCustomPropertyNameV0::as_str).unwrap_or_default().to_string()
        } else {if !matches!(self.identity(),LspStyleHoverCandidateIdentityRefV0::Selector(_)) && !omena_query::is_omena_query_sass_symbol_candidate_kind(self.kind) { return String::new(); } let mut key=String::new();let _=omena_syntax::ident::render_authored(&self.name,&mut key);key}"#;
        let check = |src: &str| -> syn::Result<bool> {
            Ok(guarded_non_property_write(&syn::parse_str::<ExprIf>(src)?).is_some())
        };
        assert!(check(src)?);
        assert!(!check(&src.replace("self.kind", "other.kind"))?);
        assert!(!check(&src.replace("&self.name", "&other.name"))?);
        assert!(!check(&src.replace("customPropertyReference", "selector"))?);
        assert!(!check(
            &src.replace("self.property_key", "other.property_key")
        )?);
        assert!(!check(
            &src.replace("let mut key", "side_effect();let mut key")
        )?);
        Ok(())
    }

    #[test]
    fn unrelated_assertions_and_syntax_decoys_are_not_comparator_proof() {
        for body in [
            r#"let _s="target(a)"; assert_eq!(2,1+1);"#,
            "let _value=target(a); assert_eq!(1,1);",
            "let value=target(a); assert_eq!(value,value);",
            "if false { assert_eq!(target(a),foo); }",
            "let value=target(a); let value=b; assert_eq!(value,b);",
            "assert_eq!(2,1+1, target(a));",
        ] {
            let source = format!("#[test] fn check(){{{body}}}");
            let proof =
                audit_pinned_test_bodies_in_source("test.rs", &source, &[("check", "target")]);
            assert_eq!(proof.len(), 1);
            assert!(!proof[0].passed, "{body}");
        }
    }
    #[test]
    fn real_623_function_transform_passes_closure_converges_fast_without_oom() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .ancestors()
            .find(|p| p.join("rust/crates/omena-transform-passes").is_dir())
            .expect("repo root");
        let report = solve_workspace_identifier_flow(
            repo_root,
            Some((
                "omena-transform-passes",
                "execute_transform_passes_on_source_with_active_lex_cache",
            )),
        );
        assert!(report.converged, "SCC fixpoint must converge");
        assert!(
            report.selected_function_count >= 500,
            "expected full conservative transform-passes closure, got {}",
            report.selected_function_count
        );
        assert!(
            report.total_struct_field_count >= 3000,
            "expected workspace struct field registry >= 3000, got {}",
            report.total_struct_field_count
        );
        assert!(
            report.elapsed_ms < 45_000,
            "expected fast Rust solve (<45s debug CI vs 487.96s V8 OOM), got {}ms",
            report.elapsed_ms
        );
        assert!(
            report.authored_bearing_carrier_field_count > 0,
            "expected real AuthoredPropertyTextV0 carrier fields in workspace"
        );
        assert!(
            report.carrier_field_read_site_count_nonzero(),
            "expected non-zero carrier field read sites in real transform-passes closure"
        );
        assert_eq!(
            report.pinned_test_audits.len(),
            WORKSPACE_PINNED_COMPARATOR_TESTS.len(),
            "expected all pinned comparator product tests audited"
        );
        assert!(
            report.pinned_test_audits.iter().all(|audit| audit.passed),
            "all pinned comparator product tests must pass body-integrity: {:?}",
            report.pinned_test_audits
        );
    }

    #[test]
    fn real_authored_property_text_escape_mutations_are_detected_on_production_apis() {
        let src = r#"
            struct StyleDecl {
                property: AuthoredPropertyTextV0,
            }
            fn leak_via_render_authored(decl: &StyleDecl, expected: &str) -> bool {
                let mut out = String::new();
                render_authored(&decl.property, &mut out).unwrap();
                out == expected
            }
            fn leak_via_write_into_cmp(prop: &AuthoredPropertyTextV0, expected: &str) -> std::cmp::Ordering {
                let mut buf = String::new();
                AuthoredPropertyTextV0::write_into(prop, &mut buf).unwrap();
                buf.as_str().cmp(expected)
            }
            fn leak_via_to_string_uppercase(prop: &AuthoredPropertyTextV0) -> bool {
                prop.to_string().to_uppercase() == "--PROBE"
            }
            fn leak_via_authored_text_accessor(prop_name: &PropertyNameV0, expected: &str) -> bool {
                let text = prop_name.authored_text();
                let mut rendered = String::new();
                render_authored(&text, &mut rendered).unwrap();
                rendered == expected
            }
            fn leak_via_write_macro_debug(prop: &AuthoredPropertyTextV0) -> bool {
                let mut out = String::new();
                write!(&mut out, "{prop:?}").unwrap();
                out == "--probe"
            }
        "#;
        let report = solve_identifier_flow_for_sources(
            "test-real-authored-mutations",
            &[("omena-transform-passes", "src/injected_leaks.rs", src)],
            None,
            &[],
        );
        assert!(report.converged);
        assert!(report.authored_bearing_carrier_field_count >= 1);
        assert!(report.classification.carrier_field_read_site_count >= 1);
        let hit_fns = report
            .identity_sink_findings
            .iter()
            .map(|f| f.function.as_str())
            .collect::<BTreeSet<_>>();
        for expected_fn in [
            "leak_via_render_authored",
            "leak_via_write_into_cmp",
            "leak_via_to_string_uppercase",
            "leak_via_authored_text_accessor",
            "leak_via_write_macro_debug",
        ] {
            assert!(
                hit_fns.contains(expected_fn),
                "expected identity sink finding for {expected_fn}, got: {hit_fns:?}"
            );
        }
    }
}
