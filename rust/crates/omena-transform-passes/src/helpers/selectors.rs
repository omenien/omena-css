use omena_syntax::ident::class_selector_name_end;

pub(crate) fn split_css_selector_list(selector: &str) -> Option<Vec<String>> {
    Some(
        omena_parser::css_selector_branches(selector, omena_parser::StyleDialect::Css)?
            .into_iter()
            .map(|branch| selector[branch.range].trim().to_owned())
            .collect(),
    )
}

pub(crate) fn css_class_selector_name_end(selector: &str, start: usize) -> usize {
    class_selector_name_end(selector, start).unwrap_or(start)
}
