use std::collections::BTreeSet;

use omena_parser::{collect_custom_property_registrations_v0, lex};
use omena_query_checker_orchestrator::OmenaCheckerCustomPropertyRegistrationInputV0 as Registration;
use omena_syntax::ident::CanonicalCustomPropertyNameV0 as Key;

use super::omena_parser_dialect_for_style_path;

pub(in crate::style) fn registration_inventory(
    style_uri: &str,
    source: &str,
) -> (Vec<Registration>, BTreeSet<Key>) {
    let dialect = omena_parser_dialect_for_style_path(style_uri);
    let lexed = lex(source, dialect);
    let facts = collect_custom_property_registrations_v0(lexed.tokens());
    // A conditional registration may override one at top level. A
    // projection without the enclosing guard cannot choose either.
    let nested = facts
        .iter()
        .filter(|r| r.nested)
        .map(|r| r.name.to_custom_key())
        .collect::<BTreeSet<_>>();
    let inputs = facts
        .into_iter()
        .filter(|r| !nested.contains(&r.name.to_custom_key()))
        .map(|r| Registration {
            name: r.name,
            syntax: r.syntax,
            inherits: r.inherits,
            initial_value: r.initial_value,
        })
        .collect();
    (inputs, nested)
}
