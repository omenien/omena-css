//! Product boundary for the independent cascade and transform comparisons.
//! Callers supply raw CSS, not a list of winners from the proof producer.
use omena_checker::CanonicalSelector;
use omena_parser::{StyleDialect, parse_only};
use omena_transform_cst::all_transform_pass_kinds;
use omena_transform_passes as passes;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    time::Instant,
};

fn check(row: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let src = row["source"].as_str().unwrap_or_default();
    let id = &row["id"];
    if let Some(selector) = row["selector"].as_str() {
        let direct = CanonicalSelector::try_from_canonical(selector);
        let decoded: Result<CanonicalSelector, _> = serde_json::from_value(row["selector"].clone());
        let parsed = parse_only(&format!("{selector}{{}}"), StyleDialect::Css);
        let mut tree = vec![];
        if row["inspect"].as_bool() == Some(true) {
            for n in parsed.syntax().descendants_with_tokens() {
                tree.push(format!(
                    "{}{:?}@{:?}",
                    " ".repeat(n.ancestors().count()),
                    n.kind(),
                    n.text_range()
                ));
            }
        }
        let canonical =
            omena_parser::canonical_selector_ast_from_source(selector, StyleDialect::Css);
        let ast=canonical.map(|a|json!({"text":a.authored(),"nesting":a.nesting_token_count(),"branches":a.branches().len()}));
        return Ok(
            json!({"id":id,"selector":selector,"direct":direct.ok(),"decoded":decoded.ok(),"errors":parsed.errors().len(),"tree":tree,"ast":ast}),
        );
    }
    if let Some(pair) = row["pair"].as_array() {
        let a = pair[0].as_str().ok_or("selector A")?;
        let b = pair[1].as_str().ok_or("selector B")?;
        return Ok(
            json!({"id":id,"pair":pair,"verdict":format!("{:?}",omena_cascade::selector_co_match_verdict(a,b))}),
        );
    }
    if row["diagnostics"].as_bool() == Some(true) {
        let style_path = "test.css";
        let styles = [omena_query::OmenaQueryStyleSourceInputV0 {
            style_path: style_path.into(),
            style_source: src.into(),
        }];
        let diagnostics = std::panic::catch_unwind(|| {
            omena_query::summarize_omena_query_style_diagnostics_for_workspace_file(
                style_path,
                &styles,
                &[],
                &[],
                None,
            )
        });
        return Ok(json!({"id":id,"panic":diagnostics.is_err(),"diagnostics":diagnostics.ok()}));
    }
    let all = all_transform_pass_kinds();
    if row["catalog"].as_bool() == Some(true) {
        return Ok(
            json!({"id":id,"catalog":all.map(|p|p.id()).as_slice(),"registry":passes::default_transform_pass_registry()}),
        );
    }
    let requested = row["passes"]
        .as_array()
        .ok_or("pass list")?
        .iter()
        .map(|n| {
            all.iter()
                .copied()
                .find(|p| Some(p.id()) == n.as_str())
                .ok_or("unknown pass")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let ctx = if let Some(c) = row.get("context") {
        serde_json::from_value(c.clone())?
    } else {
        passes::TransformExecutionContextV0::default()
    };
    let started = Instant::now();
    let summary = if let Some(path) = row["path"].as_str() {
        let ids = requested
            .iter()
            .map(|p| p.id().to_owned())
            .collect::<Vec<_>>();
        if row["closed"].as_bool() == Some(true) {
            let styles = [omena_query::OmenaQueryStyleSourceInputV0 {
                style_path: path.into(),
                style_source: src.into(),
            }];
            omena_query::execute_omena_query_consumer_build_style_sources_with_context(
                path,
                &styles,
                &ids,
                &ctx,
                &[],
            )?
            .execution
        } else {
            omena_query::execute_omena_query_consumer_build_style_source_with_context(
                path, src, &ids, &ctx,
            )
            .execution
        }
    } else {
        passes::execute_transform_passes_on_source_with_dialect_and_context(
            src,
            StyleDialect::Css,
            &requested,
            &ctx,
        )
    };
    let ns = started.elapsed().as_nanos();
    let full = row["full"].as_bool().unwrap_or(false).then_some(&summary);
    Ok(
        json!({"id":id,"ns":ns,"output":summary.output_css,"mutations":summary.mutation_count,"executed":summary.executed_pass_ids,"plan":summary.ordered_pass_ids,"removed":summary.semantic_removals,"full":full}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for input in io::stdin().lock().lines() {
        let row: Value = serde_json::from_str(&input?)?;
        writeln!(out, "{}", check(&row)?)?;
    }
    Ok(())
}
