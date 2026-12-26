use crate::{
    io::read_source,
    output::{CliOutputMetadataV0, print_json},
    paths::path_string,
};
use omena_query::summarize_omena_query_consumer_check_style_source;
use std::path::{Path, PathBuf};

pub(crate) fn facts_file(path: PathBuf, json: bool) -> Result<(), String> {
    let source = read_source(&path)?;
    let summary = summarize_omena_query_consumer_check_style_source(&path_string(&path), &source);

    if json {
        print_json(CliOutputMetadataV0::new("omena-cli.facts"), &summary)?;
        return Ok(());
    }

    println!("file: {}", summary.style_path);
    println!("dialect: {}", summary.dialect);
    println!("tokens: {}", summary.token_count);
    println!("parse errors: {}", summary.parser_error_count);
    println!("class selectors: {}", summary.class_selector_count);
    println!("custom properties: {}", summary.custom_property_count);
    println!("keyframes: {}", summary.keyframe_count);
    Ok(())
}

pub(crate) fn facts_report_value(path: &Path) -> Result<serde_json::Value, String> {
    let source = read_source(path)?;
    serde_json::to_value(summarize_omena_query_consumer_check_style_source(
        &path_string(path),
        &source,
    ))
    .map_err(|error| format!("failed to serialize parser facts: {error}"))
}

pub(crate) fn check_target_file(path: PathBuf, query: &str, json: bool) -> Result<(), String> {
    let source = read_source(&path)?;
    let check = omena_query::check_omena_query_style_target(&path_string(&path), &source, query)?;
    if json {
        return print_json(CliOutputMetadataV0::new("omena-cli.check-target"), &check);
    }
    let target = &check.target_query;
    println!(
        "{} ({}) {}",
        target.normalized_query, target.profile_id, target.target_data_snapshot_id
    );
    if let Some(reason) = &target.resolution_error {
        println!("{reason}");
    }
    for item in check.conditions {
        println!(
            "{}..{} @supports {}  {:?} ({})",
            item.source_span_start,
            item.source_span_end,
            item.witness.condition,
            item.witness.verdict,
            item.witness.reason
        );
    }
    Ok(())
}
