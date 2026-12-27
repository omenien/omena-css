use crate::{
    domains::css_module_global::{
        CssModuleScopeBlock, CssModuleScopeBlockKind, css_module_scope_kind_for_range,
    },
    helpers::{
        collections::push_unique_string, identifiers::css_identifier_names_match,
        rules::SimpleRuleSlice,
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectorListClassTreeShakePlan {
    pub(crate) reachable_selector: Option<String>,
    pub(crate) removed_local_class_names: Vec<String>,
}

pub(crate) fn selector_list_class_tree_shake_plan(
    selector: &str,
    reachable_class_names: &[String],
    dialect: omena_parser::StyleDialect,
) -> Option<SelectorListClassTreeShakePlan> {
    let branches = omena_parser::css_selector_branches(selector, dialect)?;
    let mut owner_class_names = Vec::new();
    let mut reachable_branches = Vec::new();
    for branch in branches {
        // A positive necessary class gates deletion. Every local site
        // contributes to the emitted surface, even in :not() or :has().
        // Do not erase an observed binding as a side effect of deleting a
        // different owner. Report all and only sites of removed branches.
        let mut names = branch
            .local_sites
            .iter()
            .map(|site| &selector[usize::from(site.range.start())..usize::from(site.range.end())]);
        if branch.owners.is_empty()
            || names
                .clone()
                .any(|name| class_name_is_reachable(name, reachable_class_names))
        {
            reachable_branches.push(selector[branch.range].trim());
        } else {
            for name in &mut names {
                push_unique_string(&mut owner_class_names, name.to_owned());
            }
        }
    }
    if owner_class_names.is_empty() {
        return None;
    }

    Some(SelectorListClassTreeShakePlan {
        reachable_selector: (!reachable_branches.is_empty()).then(|| reachable_branches.join(", ")),
        removed_local_class_names: owner_class_names,
    })
}

pub(crate) fn rule_matches_reachable_class_context(
    selector: &str,
    reachable_class_names: &[String],
) -> bool {
    if reachable_class_names.is_empty() {
        return true;
    }

    !matches!(
        selector_list_class_tree_shake_plan(
            selector,
            reachable_class_names,
            omena_parser::StyleDialect::Css
        ),
        Some(SelectorListClassTreeShakePlan {
            reachable_selector: None,
            ..
        })
    )
}

pub(crate) fn rule_slice_matches_reachable_class_context(
    rule: &SimpleRuleSlice,
    scope_blocks: &[CssModuleScopeBlock],
    reachable_class_names: &[String],
) -> bool {
    if css_module_scope_kind_for_range(rule.start, rule.end, scope_blocks)
        == Some(CssModuleScopeBlockKind::Global)
    {
        return true;
    }
    rule_matches_reachable_class_context(&rule.selector, reachable_class_names)
}

pub(crate) fn class_name_is_reachable(class_name: &str, reachable_class_names: &[String]) -> bool {
    reachable_class_names
        .iter()
        .filter_map(|name| normalize_reachable_class_name(name))
        .any(|name| css_identifier_names_match(name, class_name))
}

pub(crate) fn normalize_reachable_class_name(name: &str) -> Option<&str> {
    let name = name.trim();
    let name = name.strip_prefix('.').unwrap_or(name);
    if name.is_empty() {
        return None;
    }
    Some(name)
}

/// A declaration can be live even where the enclosing text is not a
/// replaceable simple rule (nested rules, comments, Sass escape, etc.).
/// Use the innermost effective selector provided by the CST. Do not walk
/// through an unresolved escape to claim an unrelated lexical owner.
pub(crate) fn declaration_is_live(
    declaration: &omena_parser::ParserDeclarationSyntaxFactV0,
    scope_blocks: &[CssModuleScopeBlock],
    reachable: &[String],
) -> bool {
    let span = &declaration.byte_span;
    if declaration.unresolved_at_root.is_some()
        || reachable.is_empty()
        || css_module_scope_kind_for_range(span.start, span.end, scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
    {
        return true;
    }
    let Some(context) = declaration.selector_contexts.last() else {
        return true;
    };
    context.selector_members.is_empty()
        || context
            .selector_members
            .iter()
            .any(|selector| rule_matches_reachable_class_context(selector, reachable))
}

#[cfg(test)]
mod tests {
    use super::class_name_is_reachable;

    #[test]
    fn reachability_uses_decoded_class_identity_but_not_emitted_tokens() {
        let author_spelling = vec![r"c\61 rd".to_string()];

        // Raw and decoded names are both source-producible. The emitted token
        // belongs to the later rewrite plane and is not an author-name alias.
        assert!(class_name_is_reachable(r"c\61 rd", &author_spelling));
        assert!(class_name_is_reachable("card", &author_spelling));
        assert!(!class_name_is_reachable("_card_0", &author_spelling));
    }
}
