use std::collections::BTreeMap;

use omena_syntax::ident::{AuthoredPropertyTextV0, CanonicalCustomPropertyNameV0, PropertyNameV0};

#[derive(Debug, Clone)]
pub(super) struct QueryCustomPropertyReferenceV0 {
    pub(super) authored: AuthoredPropertyTextV0,
    pub(super) key: CanonicalCustomPropertyNameV0,
}

impl PartialEq for QueryCustomPropertyReferenceV0 {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for QueryCustomPropertyReferenceV0 {}

pub(super) fn collect_query_var_references_in_value(value: &str) -> Vec<AuthoredPropertyTextV0> {
    collect_query_var_reference_facts_in_value(value)
        .into_iter()
        .map(|reference| reference.authored)
        .collect()
}

pub(super) fn collect_query_var_reference_facts_in_value(
    value: &str,
) -> Vec<QueryCustomPropertyReferenceV0> {
    if !value.contains('(') {
        return Vec::new();
    }
    let lexed = omena_parser::lex(value, omena_parser::StyleDialect::Css);
    let mut references = BTreeMap::new();
    for token in omena_parser::custom_property_reference_tokens_v0(lexed.tokens()) {
        let authored = PropertyNameV0::from_authored(&token.text).authored_text();
        references
            .entry(authored.to_custom_key())
            .or_insert(authored);
    }
    references
        .into_iter()
        .map(|(key, authored)| QueryCustomPropertyReferenceV0 { authored, key })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn authored_text(property: &AuthoredPropertyTextV0) -> String {
        let mut text = String::new();
        let _ = omena_syntax::ident::render_authored(property, &mut text);
        text
    }

    #[test]
    fn empty_fallback_is_a_real_read_but_trivia_is_not() {
        let values = collect_query_var_references_in_value(
            "VAR(/*1*/--x,) var(--x ()) var(--x()) /* var(--y) */ 'var(--z)' avar(--z)",
        );
        assert_eq!(
            values.iter().map(authored_text).collect::<Vec<_>>(),
            ["--x"]
        );
    }
    #[test]
    fn nested_var_fallbacks_remain_value_facts_not_declaration_scanning() {
        assert_eq!(
            collect_query_var_references_in_value("linear-gradient(var(--a), var(--b, var(--c)))")
                .iter()
                .map(authored_text)
                .collect::<Vec<_>>(),
            ["--a", "--b", "--c"]
        );
        assert!(collect_query_var_references_in_value("'var(--quoted)'").is_empty());
    }

    #[test]
    fn var_reference_facts_share_custom_property_escape_identity() {
        let references = collect_query_var_reference_facts_in_value(
            r"linear-gradient(var(--foo), var(--f\6f o))",
        );

        assert_eq!(references.len(), 1);
        assert_eq!(authored_text(&references[0].authored), "--foo");
        assert_eq!(references[0].key.as_str(), "--foo");
    }

    #[test]
    fn var_reference_kind_is_classified_after_escape_decoding() {
        let references = collect_query_var_reference_facts_in_value(r"var(\2d\2d FOO)");

        assert_eq!(references.len(), 1);
        assert_eq!(authored_text(&references[0].authored), r"\2d\2d FOO");
        assert_eq!(references[0].key.as_str(), "--FOO");
    }

    #[test]
    fn query_custom_property_reference_identity_uses_custom_property_keys() {
        let plain = collect_query_var_reference_facts_in_value("var(--foo)");
        let escaped = collect_query_var_reference_facts_in_value(r"var(--f\6f o)");
        let different_case = collect_query_var_reference_facts_in_value("var(--FOO)");

        assert_eq!(plain[0], escaped[0]);
        assert_ne!(plain[0], different_case[0]);
    }
}
