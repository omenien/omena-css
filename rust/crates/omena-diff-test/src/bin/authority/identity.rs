//! Declaration-side audit. Use the parsed crate owners rather than path-spelling
//! checks at call sites. Raw constructors on a local type need not be used.
use super::*;
use quote::ToTokens;
use syn::{ImplItem, Type, Visibility};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct IdentityRow {
    carrier: &'static str,
    definition: &'static str,
    issuer: &'static str,
    comparison: &'static str,
    factories: BTreeSet<String>,
    validated_decoder: bool,
}

struct Policy {
    name: &'static str,
    file: &'static str,
    issuer: &'static str,
    comparison: &'static str,
    decoder: bool,
    factories: &'static [&'static str],
}

const POLICIES: &[Policy] = &[
    Policy {
        name: "ModuleIdV0",
        file: "omena-parser/src/closed_world/contract.rs",
        issuer: "omena-resolver::issue_module",
        comparison: "canonical path, package root, name and export",
        decoder: true,
        factories: &[],
    },
    Policy {
        name: "ModuleInstanceKeyV0",
        file: "omena-parser/src/closed_world/contract.rs",
        issuer: "ModuleInstanceKeyV0::new",
        comparison: "sealed module and configuration",
        decoder: true,
        factories: &["new", "unconfigured"],
    },
    Policy {
        name: "StableNodeKeyU64V0",
        file: "omena-transform-cst/src/lib.rs",
        issuer: "StableNodeKeyIssuerV0::issue",
        comparison: "checked semantic key and ordinal",
        decoder: false,
        factories: &[],
    },
    Policy {
        name: "IrNodeIdV0",
        file: "omena-transform-cst/src/transform_ir.rs",
        issuer: "IrNodeIdV0::issued",
        comparison: "arena and live slot witness",
        decoder: false,
        factories: &[],
    },
    Policy {
        name: "SelectorCanonicalIdentityV0",
        file: "omena-semantic/src/selector_identity.rs",
        issuer: "SelectorCanonicalIdentityV0::from_canonical_key",
        comparison: "canonical CSS class key with safety payload",
        decoder: false,
        factories: &[],
    },
];

fn type_name(ty: &Type) -> Option<String> {
    let Type::Path(ty) = ty else { return None };
    Some(ty.path.segments.last()?.ident.to_string())
}

fn only_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg") && a.parse_args::<syn::Ident>().is_ok_and(|id| id == "test")
    })
}

struct Census<'a> {
    policy: &'a Policy,
    aliases: BTreeSet<String>,
    fields: usize,
    factories: BTreeSet<String>,
    decoders: usize,
    comparison: bool,
    failures: Vec<String>,
}

impl Census<'_> {
    fn check_method(&mut self, method: &syn::ImplItemFn) {
        if only_test(&method.attrs)
            || matches!(method.vis, Visibility::Inherited)
            || method.sig.receiver().is_some()
        {
            return;
        }
        let name = method.sig.ident.to_string();
        // Static non-constructors have pinned receiver-free signatures.
        let output = method.sig.output.to_token_stream().to_string();
        if self.policy.name == "ModuleIdV0" && name == "is_canonical_str" && output == "-> bool" {
            return;
        }
        if self.policy.name == "ModuleInstanceKeyV0"
            && matches!(name.as_str(), "serialize_paths" | "serialize_optional_path")
            && output.contains("S :: Ok")
        {
            return;
        }
        let first = method.sig.inputs.first().and_then(|a| match a {
            syn::FnArg::Typed(t) => type_name(&t.ty),
            _ => None,
        });
        if !self.policy.factories.contains(&name.as_str()) || first.as_deref() != Some("ModuleIdV0")
        {
            self.failures
                .push(format!("unreviewed public factory {name}"));
        }
        self.factories.insert(name);
    }
}

impl<'ast> Visit<'ast> for Census<'_> {
    fn visit_item_mod(&mut self, m: &'ast ItemMod) {
        if !only_test(&m.attrs) {
            visit::visit_item_mod(self, m);
        }
    }
    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        if item.ident != self.policy.name || only_test(&item.attrs) {
            return;
        }
        self.fields += 1;
        if item
            .fields
            .iter()
            .any(|f| !matches!(f.vis, Visibility::Inherited))
        {
            self.failures.push("exposed representation".into());
        }
        let attrs = item
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("derive"))
            .map(|a| a.meta.to_token_stream().to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let derives = attrs
            .split(|c: char| !c.is_alphanumeric())
            .collect::<Vec<_>>();
        if derives.contains(&"Deserialize")
            || derives.contains(&"Default")
            || derives.contains(&"From")
        {
            self.failures.push("unchecked derived constructor".into());
        }
        self.comparison |= derives.contains(&"PartialEq");
    }
    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        if only_test(&item.attrs)
            || !type_name(&item.self_ty).is_some_and(|name| self.aliases.contains(&name))
        {
            return;
        }
        if let Some((path, _)) = &item.trait_ {
            let Some(name) = path.segments.last() else {
                return;
            };
            match name.ident.to_string().as_str() {
                "Deserialize" => {
                    self.decoders += 1;
                    let body = item.to_token_stream().to_string();
                    let required = if self.policy.name == "ModuleIdV0" {
                        &[
                            "module_identity_digest",
                            "wire . canonical_id != expected",
                            "wire . issuer !=",
                        ][..]
                    } else {
                        &[
                            "Self :: new",
                            "instance . canonical_id != wire . canonical_id",
                        ][..]
                    };
                    if !required.iter().all(|n| body.contains(n)) {
                        self.failures
                            .push("decoder no longer checks issued representation".into());
                    }
                }
                "PartialEq" => self.comparison = true,
                "From" | "TryFrom" | "Default" | "FromStr" | "FromIterator" | "DerefMut" => self
                    .failures
                    .push(format!("new constructor or mutation trait {}", name.ident)),
                _ => {}
            }
        } else {
            for entry in &item.items {
                match entry {
                    ImplItem::Fn(method) => self.check_method(method),
                    ImplItem::Const(c) if !matches!(c.vis, Visibility::Inherited) => self
                        .failures
                        .push(format!("public identity constant {}", c.ident)),
                    ImplItem::Macro(_) => self
                        .failures
                        .push("unreviewed macro in identity impl".into()),
                    _ => {}
                }
            }
        }
    }
}

fn evaluate(policy: &Policy, files: &[syn::File]) -> (IdentityRow, Vec<String>) {
    let mut visitor = Census {
        policy,
        aliases: BTreeSet::from([policy.name.to_string()]),
        fields: 0,
        factories: BTreeSet::new(),
        decoders: 0,
        comparison: false,
        failures: Vec::new(),
    };
    // Resolve local type and use aliases independently of item order.
    let mut names = BTreeMap::new();
    for file in files {
        for item in &file.items {
            match item {
                Item::Use(u) if !only_test(&u.attrs) => {
                    collect_use_aliases(&u.tree, "", &mut names)
                }
                Item::Type(a) if let Some(target) = type_name(&a.ty) => {
                    names.insert(a.ident.to_string(), target);
                }
                _ => {}
            }
        }
    }
    loop {
        let before = visitor.aliases.len();
        for (alias, target) in &names {
            if target
                .rsplit("::")
                .next()
                .is_some_and(|n| visitor.aliases.contains(n))
            {
                visitor.aliases.insert(alias.clone());
            }
        }
        if before == visitor.aliases.len() {
            break;
        }
    }
    for file in files {
        visitor.visit_file(file);
    }
    if visitor.fields != 1 || !visitor.comparison || visitor.decoders != usize::from(policy.decoder)
    {
        visitor.failures.push(format!(
            "definition/eq/decoder counts {}/{}/{}",
            visitor.fields, visitor.comparison, visitor.decoders
        ));
    }
    if visitor.factories.len() != policy.factories.len() {
        visitor.failures.push("factory inventory changed".into());
    }
    (
        IdentityRow {
            carrier: policy.name,
            definition: policy.file,
            issuer: policy.issuer,
            comparison: policy.comparison,
            factories: visitor.factories,
            validated_decoder: visitor.decoders == 1,
        },
        visitor.failures,
    )
}

pub(super) fn audit(
    root: &Path,
    violations: &mut Vec<AuthorityViolationV0>,
) -> Result<Vec<IdentityRow>, String> {
    let mut rows = Vec::new();
    for policy in POLICIES {
        let mut paths = Vec::new();
        let owner = root.join("rust/crates").join(policy.file);
        let base = owner
            .ancestors()
            .find(|p| p.ends_with("src"))
            .ok_or("missing crate root")?;
        collect_rs_files(base, &mut paths)?;
        paths.sort();
        let mut files = Vec::new();
        for path in paths {
            let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            if text.contains(policy.name) || text.contains("impl ") {
                files.push(syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))?);
            }
        }
        let (row, failures) = evaluate(policy, &files);
        for reason in failures {
            violations.push(AuthorityViolationV0 {
                rule: "g141.identity-issuance",
                file: policy.file.into(),
                detail: format!("{}: {reason}", policy.name),
            });
        }
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_owner_refuses_new_constructors_even_if_unused() -> Result<(), String> {
        let root = find_repo_root().join("rust/crates");
        for policy in POLICIES {
            let src = fs::read_to_string(root.join(policy.file)).map_err(|e| e.to_string())?;
            let parsed = syn::parse_file(&src).map_err(|e| e.to_string())?;
            let (_, baseline) = evaluate(policy, std::slice::from_ref(&parsed));
            assert!(baseline.is_empty(), "{} {baseline:?}", policy.name);
            for expr in [
                "impl Alias { pub fn from_unchecked(_: &str)->Self {unreachable!()} }",
                "impl From<String> for Alias {fn from(_:String)->Self{unreachable!()}}",
                "#[cfg(not(test))] impl Alias {pub fn bypass(_:usize)->Self {unreachable!()}}",
            ] {
                let mutation = syn::parse_file(&format!("type Alias = {}; {expr}", policy.name))
                    .map_err(|e| e.to_string())?;
                let (_, failures) = evaluate(policy, &[parsed.clone(), mutation]);
                assert!(!failures.is_empty(), "{} accepted {expr}", policy.name);
            }
        }
        Ok(())
    }
}
