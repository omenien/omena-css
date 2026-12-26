//! Compare the shipping validator, refinement and actual cascade query on the same input.
use omena_abstract_value::{
    validate_registered_property_value_v0, validate_standard_property_value_v0,
};
use omena_parser::ParserPositionV0;
use omena_query::{OmenaQueryEngineInputV2, read_omena_query_cascade_at_position};
use omena_refinement::summarize_calc_dimension_diagnostics_v0;
use omena_syntax::ident::AuthoredPropertyTextV0;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    time::Instant,
};

fn probe(row: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let property = row["property"].as_str().ok_or("property")?;
    let text = row["value"].as_str().ok_or("value")?;
    let start = Instant::now();
    let v = match row["syntax"].as_str() {
        Some(syntax) => validate_registered_property_value_v0(syntax, text),
        None => validate_standard_property_value_v0(property, text),
    };
    let ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let hint = summarize_calc_dimension_diagnostics_v0(
        &AuthoredPropertyTextV0::new(property),
        &[text.to_owned()],
    );
    let hint_ns = start.elapsed().as_nanos();
    let mut value = json!({"id":row["id"],"class":v.class,"reason":v.reason,"hints":hint.diagnostics.iter().map(|d|d.kind).collect::<Vec<_>>(),"validationNs":ns,"hintNs":hint_ns});
    let start = Instant::now();
    let ty = omena_abstract_value::type_css_math_v0(property, text);
    value["typeNs"] = json!(start.elapsed().as_nanos());
    value["type"] = serde_json::to_value(ty)?;
    if let Some(t) = ty {
        let back: omena_abstract_value::CssMathJudgementV0 =
            serde_json::from_value(value["type"].clone())?;
        if back != t {
            return Err("typed arithmetic witness did not round trip".into());
        }
    }
    if let Some(source) = row["source"].as_str() {
        let name = row["needle"].as_str().unwrap_or(text);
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
        if row["diagnostics"] == true {
            value["diagnostics"] = serde_json::to_value(
                omena_query::summarize_omena_query_style_diagnostics_for_file(
                    "probe.css",
                    source,
                    &[],
                )
                .diagnostics,
            )?;
        }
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
