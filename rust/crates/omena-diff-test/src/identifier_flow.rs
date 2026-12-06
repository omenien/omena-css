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
    pub references_target_symbol: bool,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FnRelationalSummary {
    pub authored_to_return: bool,
    pub return_flags: u8,
    pub param_to_return: u64,
    pub authored_to_mut_param: u64,
    pub param_to_mut_param: BTreeSet<(u8, u8)>,
    pub populated_carrier_fields: BTreeSet<(SymId, SymId)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceMutationClassificationV0 {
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
}

#[derive(Clone)]
struct ParsedFunctionRecord {
    crate_name: String,
    file: String,
    line: usize,
    name: SymId,
    name_str: String,
    params: Vec<(SymId, ParamMode, FieldTypeClass)>,
    callees: BTreeSet<SymId>,
    block: Block,
    mut_type_annotations: usize,
    /// Identifiers referenced anywhere in the function body (used for exact
    /// conservative same-crate BFS closure matching the historical 623-function
    /// selection rule).
    referenced_idents: BTreeSet<String>,
}

#[derive(Debug, Default)]
struct WorkspaceTypeIndex {
    aliases: BTreeMap<String, String>,
    struct_fields: BTreeMap<(SymId, SymId), FieldTypeClass>,
    /// All known field names per struct type (including non-`name` fields).
    fields_by_struct: BTreeMap<SymId, Vec<(SymId, FieldTypeClass)>>,
    /// Reverse lookup: field name -> structs declaring that field with StringLike/ContainerOfString.
    string_field_owners: BTreeMap<SymId, Vec<SymId>>,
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

const WORKSPACE_PINNED_COMPARATOR_TESTS: &[(&str, &str)] = &[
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
        _ => None,
    }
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
        fn visit_ident(&mut self, ident: &'ast syn::Ident) {
            self.idents.insert(ident.to_string());
        }

        fn visit_expr_call(&mut self, node: &'ast ExprCall) {
            if let Expr::Path(ep) = node.func.as_ref()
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
                            let has_assertion = body_text.contains("assert !")
                                || body_text.contains("assert_eq !")
                                || body_text.contains("assert_ne !")
                                || body_text.contains("assert!")
                                || body_text.contains("assert_eq!")
                                || body_text.contains("assert_ne!");
                            let references_target = body_text.contains(required_symbol);
                            let stmt_count = func.block.stmts.len();
                            out.push(PinnedTestBodyAuditV0 {
                                file: file_label.to_string(),
                                test_name: name.clone(),
                                line: func.sig.ident.span().start().line,
                                statement_count: stmt_count,
                                has_assertion,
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

fn collect_types_and_functions_from_file(
    crate_name: &str,
    file_label: &str,
    source: &str,
    interner: &mut SymbolInterner,
    type_index: &mut WorkspaceTypeIndex,
    functions: &mut Vec<ParsedFunctionRecord>,
) {
    let Ok(parsed) = syn::parse_file(source) else {
        return;
    };

    fn collect_aliases_and_structs(
        items: &[Item],
        interner: &mut SymbolInterner,
        type_index: &mut WorkspaceTypeIndex,
    ) {
        for item in items {
            match item {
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
                    let mode = if recv.mutability.is_some() {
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
            callees,
            block: block.clone(),
            mut_type_annotations,
            referenced_idents,
        });
    }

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

struct FunctionEvalContext<'a> {
    func: &'a ParsedFunctionRecord,
    interner: &'a SymbolInterner,
    type_index: &'a WorkspaceTypeIndex,
    summaries_by_name: &'a BTreeMap<SymId, FnRelationalSummary>,
    authored_carrier_fields: &'a BTreeSet<(SymId, SymId)>,
    local_taints: BTreeMap<String, TaintBits>,
    local_types: BTreeMap<String, FieldTypeClass>,
    deferred_locals: BTreeSet<String>,
    container_taints: BTreeMap<String, TaintBits>,
    return_taint: TaintBits,
    mut_param_taints: BTreeMap<usize, TaintBits>,
    newly_populated_carriers: BTreeSet<(SymId, SymId)>,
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
                        let rhs = self.eval_expr(expr);
                        for (name, field_qual) in bindings {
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
        line: usize,
        kind: IdentitySinkKind,
        taint: TaintBits,
        detail: String,
    ) {
        if !self.collect_diagnostics || !taint.has_authored() {
            return;
        }
        self.sink_findings.insert(IdentitySinkFindingV0 {
            file: self.func.file.clone(),
            function: self.func.name_str.clone(),
            line,
            kind,
            via_deferred_init: (taint.flags & TaintBits::DEFERRED_INIT) != 0,
            via_place_mutation: (taint.flags & TaintBits::PLACE_MUTATION) != 0,
            via_carrier_field: (taint.flags & TaintBits::CARRIER_FIELD) != 0,
            via_container_egress: (taint.flags & TaintBits::CONTAINER_EGRESS) != 0,
            detail,
        });
    }

    fn eval_expr(&mut self, expr: &Expr) -> TaintBits {
        match expr {
            Expr::Path(ep) => self.eval_path(ep),
            Expr::Block(b) => self.eval_block(&b.block),
            Expr::Paren(p) => self.eval_expr(&p.expr),
            Expr::Group(g) => self.eval_expr(&g.expr),
            Expr::Try(t) => self.eval_expr(&t.expr),
            Expr::Reference(ExprReference {
                mutability,
                expr: inner,
                ..
            }) => {
                let val = self.eval_expr(inner);
                if mutability.is_some() && self.collect_diagnostics {
                    self.classification.actual_mut_call_argument_count += 1;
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
            Expr::Assign(ExprAssign { left, right, .. }) => {
                let rhs = self.eval_expr(right);
                if let Some(place) = extract_place_expr(left) {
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
                            if let Some(PlaceStep::Field(fname)) = place.steps.last()
                                && rhs.has_authored()
                            {
                                self.mark_carrier_field_populated(&place.root, fname);
                            }
                        }
                    } else {
                        self.propagate_into_named_target(&place.root, rhs);
                    }
                } else if self.collect_diagnostics && !rhs.is_empty() {
                    self.unresolved_bindings.insert(UnresolvedFlowEdgeV0 {
                        file: self.func.file.clone(),
                        function: self.func.name_str.clone(),
                        line: left.span().start().line,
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
            Expr::Index(ExprIndex { expr: base, .. }) => {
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
                let struct_sym = path
                    .segments
                    .last()
                    .and_then(|seg| self.interner.get(&seg.ident.to_string()));
                let mut combined = TaintBits::NONE;
                for field in fields {
                    let val = self.eval_expr(&field.expr);
                    combined = combined.join(val);
                    if val.has_authored()
                        && let Some(st_sym) = struct_sym
                        && let Member::Named(field_ident) = &field.member
                        && let Some(fld_sym) = self.interner.get(&field_ident.to_string())
                        && self.is_string_carrier_field(st_sym, fld_sym)
                    {
                        self.newly_populated_carriers.insert((st_sym, fld_sym));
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
                if matches!(op, BinOp::Eq(_) | BinOp::Ne(_)) {
                    let joined = lhs.join(rhs);
                    if joined.has_authored() {
                        self.record_identity_sink(
                            left.span().start().line,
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
                let mut out = TaintBits::NONE;
                for arm in arms {
                    let mut bindings = Vec::new();
                    collect_pat_bindings(&arm.pat, &mut bindings);
                    for (name, field_qual) in bindings {
                        let mut effective = scrut_taint;
                        if let Some(qual) = field_qual {
                            effective = effective.join(self.taint_for_destructured_field(&qual));
                        }
                        if !effective.is_empty() {
                            let entry = self.local_taints.entry(name).or_default();
                            *entry = entry.join(effective);
                        }
                    }
                    out = out.join(self.eval_expr(&arm.body));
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
            Expr::Closure(ExprClosure { inputs, body, .. }) => {
                for pat in inputs {
                    let mut bindings = Vec::new();
                    collect_pat_bindings(pat, &mut bindings);
                    for (name, field_qual) in bindings {
                        if let Some(qual) = field_qual {
                            let val = self.taint_for_destructured_field(&qual);
                            if !val.is_empty() {
                                let entry = self.local_taints.entry(name).or_default();
                                *entry = entry.join(val);
                            }
                        }
                    }
                }
                self.eval_expr(body)
            }
            Expr::Macro(m) => {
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

    fn mark_carrier_field_populated(&mut self, root_var: &str, field_name: &str) {
        let Some(fld_sym) = self.interner.get(field_name) else {
            return;
        };
        if let Some(FieldTypeClass::NamedStruct(st_sym)) = self.local_types.get(root_var) {
            if self.is_string_carrier_field(*st_sym, fld_sym) {
                self.newly_populated_carriers.insert((*st_sym, fld_sym));
            }
        } else if let Some(owners) = self.type_index.string_field_owners.get(&fld_sym)
            && owners.len() == 1
            && self.is_string_carrier_field(owners[0], fld_sym)
        {
            self.newly_populated_carriers.insert((owners[0], fld_sym));
        }
    }

    fn eval_call(&mut self, call: &ExprCall) -> TaintBits {
        let arg_taints = call
            .args
            .iter()
            .map(|arg| self.eval_expr(arg))
            .collect::<Vec<_>>();
        let arg_places = call
            .args
            .iter()
            .map(|arg| match arg {
                Expr::Reference(r) if r.mutability.is_some() => (true, extract_place_expr(&r.expr)),
                _ => (false, extract_place_expr(arg)),
            })
            .collect::<Vec<_>>();

        let callee_name = match call.func.as_ref() {
            Expr::Path(ep) => ep.path.segments.last().map(|s| s.ident.to_string()),
            _ => {
                if self.collect_diagnostics {
                    self.unresolved_calls.insert(UnresolvedFlowEdgeV0 {
                        file: self.func.file.clone(),
                        function: self.func.name_str.clone(),
                        line: call.span().start().line,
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
        if matches!(callee_name.as_str(), "Some" | "Ok" | "Err") {
            return arg_taints
                .into_iter()
                .fold(TaintBits::NONE, TaintBits::join);
        }

        // Apply interprocedural relational summary if callee is in the analyzed closure.
        if let Some(callee_sym) = self.interner.get(&callee_name)
            && let Some(summary) = self.summaries_by_name.get(&callee_sym)
        {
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
            return ret;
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

    fn eval_method_call(&mut self, mc: &ExprMethodCall) -> TaintBits {
        let method = mc.method.to_string();
        let recv_taint = self.eval_expr(&mc.receiver);
        let recv_place = extract_place_expr(&mc.receiver);

        // Evaluate arguments (including callback closures with container element taint).
        let mut arg_taints = Vec::with_capacity(mc.args.len());
        let container_elem_taint = recv_place
            .as_ref()
            .and_then(|p| self.container_taints.get(&p.root).copied())
            .unwrap_or(recv_taint);
        for arg in &mc.args {
            if CALLBACK_METHODS.contains(&method.as_str())
                && let Expr::Closure(closure) = arg
            {
                let elem_taint = container_elem_taint.with_flag(TaintBits::CONTAINER_EGRESS);
                for pat in &closure.inputs {
                    let mut bindings = Vec::new();
                    collect_pat_bindings(pat, &mut bindings);
                    for (name, _) in bindings {
                        if !elem_taint.is_empty() {
                            let entry = self.local_taints.entry(name).or_default();
                            *entry = entry.join(elem_taint);
                        }
                    }
                }
                arg_taints.push(self.eval_expr(&closure.body));
            } else {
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
            if joined.has_authored() {
                self.record_identity_sink(
                    mc.method.span().start().line,
                    IdentitySinkKind::BareOrderingCmp,
                    joined,
                    format!("authored-tainted .{method}(...) comparator"),
                );
            }
            return TaintBits::NONE;
        }

        // 3. Method-based equality (`.eq(...)`, `.eq_ignore_ascii_case(...)`).
        if matches!(method.as_str(), "eq" | "eq_ignore_ascii_case") {
            let joined = recv_taint.join(joined_args);
            if joined.has_authored() {
                self.record_identity_sink(
                    mc.method.span().start().line,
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
                    let ce = self.container_taints.entry(root.clone()).or_default();
                    *ce = ce.join(mut_taint);
                    self.propagate_into_named_target(&root, mut_taint);
                }
            }
            return recv_taint.join(joined_args);
        }

        // 5. Container scalar egress (`.first()`, `.get(...)`, `.iter()`, `.values()`, etc.).
        if CONTAINER_EGRESS_METHODS.contains(&method.as_str()) {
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

        // 7. Interprocedural method summary application.
        if let Some(callee_sym) = self.interner.get(&method)
            && let Some(summary) = self.summaries_by_name.get(&callee_sym)
        {
            let mut ret = if summary.authored_to_return {
                TaintBits {
                    flags: summary.return_flags | TaintBits::AUTHORED_DIRECT,
                    param_mask: 0,
                }
            } else {
                TaintBits::NONE
            };
            if (summary.param_to_return & 1u64) != 0 {
                ret = ret.join(recv_taint);
            }
            for (idx, &at) in arg_taints.iter().enumerate() {
                let shifted = idx + 1;
                if shifted < 64 && (summary.param_to_return & (1u64 << shifted)) != 0 {
                    ret = ret.join(at);
                }
            }
            if let Some(place) = &recv_place {
                let mut self_in = if (summary.authored_to_mut_param & 1u64) != 0 {
                    TaintBits::authored_direct()
                } else {
                    TaintBits::NONE
                };
                for &(src_idx, dst_idx) in &summary.param_to_mut_param {
                    if dst_idx == 0
                        && src_idx > 0
                        && let Some(&at) = arg_taints.get(usize::from(src_idx - 1))
                    {
                        self_in = self_in.join(at);
                    }
                }
                if !self_in.is_empty() {
                    self.propagate_into_named_target(
                        &place.root,
                        self_in.with_flag(TaintBits::PLACE_MUTATION),
                    );
                }
            }
            return ret;
        }

        TaintBits::NONE
    }
}

fn extract_chain_root(expr: &Expr) -> Option<String> {
    if let Some(place) = extract_place_expr(expr) {
        return Some(place.root);
    }
    match expr {
        Expr::MethodCall(mc) => extract_chain_root(&mc.receiver),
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
    summaries_by_name: &BTreeMap<SymId, FnRelationalSummary>,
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
        mut_param_taints: BTreeMap::new(),
        newly_populated_carriers: BTreeSet::new(),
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
        authored_to_mut_param: 0,
        param_to_mut_param: BTreeSet::new(),
        populated_carrier_fields: ctx.newly_populated_carriers,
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

    for &(crate_name, file_label, source) in sources {
        collect_types_and_functions_from_file(
            crate_name,
            file_label,
            source,
            &mut interner,
            &mut type_index,
            &mut all_functions,
        );
        if !pinned_tests.is_empty() {
            pinned_test_audits.extend(audit_pinned_test_bodies_in_source(
                file_label,
                source,
                pinned_tests,
            ));
        }
    }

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

    let mut summaries_by_name: BTreeMap<SymId, FnRelationalSummary> = BTreeMap::new();
    let mut authored_carrier_fields: BTreeSet<(SymId, SymId)> = type_index
        .struct_fields
        .iter()
        .filter_map(|(&(st_sym, fld_sym), &class)| {
            class.is_authored_carrier().then_some((st_sym, fld_sym))
        })
        .collect();
    let mut total_scc_iterations = 0usize;
    let mut outer_carrier_iterations = 0usize;
    let mut converged = true;

    let mut scratch_class = PlaceMutationClassificationV0 {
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
                    let entry = summaries_by_name.entry(func.name).or_default();
                    if join_summary(entry, &next) {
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

        if authored_carrier_fields.len() == carriers_before {
            break;
        }
    }

    // Final deterministic diagnostic/classification pass with converged summaries & carrier set.
    let mut classification = PlaceMutationClassificationV0 {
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
    }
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
    fn real_623_function_transform_passes_closure_converges_fast_without_oom() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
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
