//! Line-delimited probes against the actual declaration, cascade and query paths.
//! Accept raw CSS and give the oracle no access to the production graph.
use omena_cascade::{CascadeValue as V, summarize_custom_property_least_fixed_point};
use omena_parser::{ParserPositionV0, StyleDialect, collect_parser_declaration_syntax_facts};
use omena_query::{
    OmenaQueryEngineInputV2, inspect_custom_bindings_v0, read_omena_query_cascade_at_position,
};
use omena_syntax::ident::PropertyNameV0;
use omena_transform_passes::parse_static_css_cascade_value;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Write},
    time::Instant,
};

fn summary(value: Option<&V>) -> Value {
    match value {
        Some(V::Literal(s)) => json!(["literal", s]),
        Some(V::GuaranteedInvalid) | None => json!(["invalid"]),
        Some(V::Indeterminate) => json!(["unknown"]),
        Some(V::Composite(parts)) => {
            let mut result = String::new();
            let mut stack = parts.iter().rev().collect::<Vec<_>>();
            while let Some(part) = stack.pop() {
                match part {
                    V::Literal(text) => result.push_str(text),
                    V::Composite(parts) => stack.extend(parts.iter().rev()),
                    _ => return json!(["unknown"]),
                }
            }
            json!(["literal", result])
        }
        _ => json!(["unknown"]),
    }
}

fn probe(row: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let source = row["source"].as_str().ok_or("source")?;
    let selector = row["selector"].as_str().unwrap_or(".probe");
    let name = row["name"].as_str().unwrap_or("--a");
    let key = PropertyNameV0::canonical_custom_key(name);
    let start = Instant::now();
    let previous = collect_parser_declaration_syntax_facts(source, StyleDialect::Css)
        .into_iter()
        .filter_map(|d| {
            Some((
                d.property_key.as_custom()?.clone(),
                parse_static_css_cascade_value(&d.value_text)?,
            ))
        })
        .collect::<BTreeMap<_, _>>();
    let baseline = summarize_custom_property_least_fixed_point(&previous);
    let before = summary(
        baseline
            .entries
            .iter()
            .find(|v| v.name == key)
            .map(|v| &v.resolved),
    );
    let baseline_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let (result, partitions) = inspect_custom_bindings_v0(source, selector, name);
    let product_ns = start.elapsed().as_nanos();
    let mut value = json!({
        "id":row["id"],"baseline":before,"product":summary(result.values.get(&key)),
        "partitions":partitions,"cycles":result.cycles,"evidence":result.evidence,
        "baselineNs":baseline_ns,"productNs":product_ns
    });
    if row["query"] == true {
        let input = OmenaQueryEngineInputV2 {
            workspace: None,
            version: "2".into(),
            sources: vec![],
            styles: vec![],
            type_facts: vec![],
        };
        let offset = source.rfind(name).ok_or("reference")?;
        let prefix = &source[..offset];
        let pos = ParserPositionV0 {
            line: prefix.matches('\n').count(),
            character: prefix
                .rsplit('\n')
                .next()
                .unwrap_or("")
                .encode_utf16()
                .count(),
        };
        let start = Instant::now();
        let q = read_omena_query_cascade_at_position("probe.css", source, &input, pos);
        value["queryNs"] = json!(start.elapsed().as_nanos());
        value["query"] = serde_json::to_value(q)?;
    }
    Ok(value)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let row: Value = serde_json::from_str(&line?)?;
        serde_json::to_writer(&mut out, &probe(&row)?)?;
        writeln!(out)?;
    }
    Ok(())
}
