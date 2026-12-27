//! Explicit local-workspace entry point for lint rules. Inputs are owned by
//! one rule traversal. Only discovery and external interfaces may read disk.
use super::{
    EngineNapiLocalStyleReportV0, EngineNapiLocalStyleWorkspaceV0, EngineNapiPositionV0,
    EngineNapiRangeV0, EngineNapiStyleFindingV0, OmenaNapiSourceDocumentInputV0,
    OmenaNapiStyleSourceInputV0, ParserPositionV0,
    read_workspace_style_diagnostics_summary_with_resolution_inputs,
};
use omena_query::file_uri::{normalize_path_lexical, path_to_file_uri_from_normalized_path};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub(super) fn read(
    request: EngineNapiLocalStyleWorkspaceV0,
) -> napi::Result<EngineNapiLocalStyleReportV0> {
    let root = Path::new(&request.workspace_root);
    if !root.is_absolute() || !root.is_dir() {
        return Err(napi::Error::from_reason(
            "expected an absolute local diagnostics workspace directory",
        ));
    }
    let root = normalize_path_lexical(root.to_owned());
    let mut seen = BTreeSet::new();
    for path in request
        .sources
        .iter()
        .map(|s| &s.style_path)
        .chain(request.source_documents.iter().map(|s| &s.source_path))
    {
        let p = PathBuf::from(path);
        if !p.starts_with(&root) || normalize_path_lexical(p.clone()) != p || !seen.insert(p) {
            return Err(napi::Error::from_reason(format!(
                "ambiguous or out-of-workspace document {path}"
            )));
        }
    }
    if !request
        .sources
        .iter()
        .any(|s| s.style_path == request.target_path)
    {
        return Err(napi::Error::from_reason(
            "diagnostics target missing from current style inputs",
        ));
    }
    let mut sources = request
        .sources
        .into_iter()
        .map(|s| OmenaNapiStyleSourceInputV0 {
            style_path: s.style_path,
            style_source: s.style_source,
        })
        .collect::<Vec<_>>();
    let documents = request
        .source_documents
        .into_iter()
        .map(|s| OmenaNapiSourceDocumentInputV0 {
            source_path: s.source_path,
            source_source: s.source_source,
            source_syntax_index: None,
            has_unresolved_style_import: s.has_unresolved_style_import.unwrap_or(false),
        })
        .collect::<Vec<_>>();
    let inputs = omena_query::load_omena_query_workspace_style_resolution_inputs(
        Some(&path_to_file_uri_from_normalized_path(&root)),
        &[],
    );
    let (interfaces, extra) =
        omena_query::resolve_local_style_diagnostic_inputs(&sources, &[], &inputs);
    sources.extend(extra);
    let report = read_workspace_style_diagnostics_summary_with_resolution_inputs(
        &request.target_path,
        &sources,
        &documents,
        &inputs.package_manifests,
        &inputs,
        &interfaces.external_sifs,
        Some("sif"),
    )?;
    let diagnostics = report
        .diagnostics
        .into_iter()
        .map(|finding| {
            Ok(EngineNapiStyleFindingV0 {
                code: finding.code.to_owned(),
                severity: finding.severity.to_owned(),
                message: finding.message,
                range: EngineNapiRangeV0 {
                    start: position(finding.range.start)?,
                    end: position(finding.range.end)?,
                },
            })
        })
        .collect::<napi::Result<Vec<_>>>()?;
    Ok(EngineNapiLocalStyleReportV0 {
        target_path: request.target_path,
        diagnostics,
    })
}

fn position(p: ParserPositionV0) -> napi::Result<EngineNapiPositionV0> {
    let offset = |offset| {
        i32::try_from(offset)
            .map_err(|_| napi::Error::from_reason("diagnostic location exceeds int32 range"))
    };
    Ok(EngineNapiPositionV0 {
        line: offset(p.line)?,
        character: offset(p.character)?,
    })
}
