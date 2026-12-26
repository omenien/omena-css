//! Exercise the same snapshot and class usage query as CLI/editor clients.
//! The independent reader receives only source text and wire responses.
use omena_query::{
    OmenaQueryExplainInputV0 as Explain, OmenaQueryStyleSourceInputV0 as Style,
    OmenaSdkSnapshotRequestV0 as Request, OmenaSdkWorkspaceV0 as Workspace,
    OmenaWorkspaceSnapshotBindingV0 as Binding, OmenaWorkspaceSnapshotSourceV0 as Source,
    OmenaWorkspaceSnapshotTransferV0 as Transfer, explain_omena_query,
    inspect_usage_diagnostics as unused, reconstruct_omena_workspace_snapshot_sources_v0,
};
use omena_resolver::OmenaResolverBundlerPathAliasMappingV0 as Alias;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
    time::Instant,
};

#[derive(Deserialize)]
struct Case {
    styles: BTreeMap<String, String>,
    sources: BTreeMap<String, String>,
    #[serde(default)]
    aliases: BTreeMap<String, String>,
    #[serde(default)]
    paths: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    manifests: BTreeMap<String, String>,
    query: String,
    name: String,
    closed: bool,
    #[serde(default)]
    expected: Option<Binding>,
    #[serde(default)]
    edits: Vec<BTreeMap<String, String>>,
}

fn styles(map: BTreeMap<String, String>) -> Vec<Style> {
    map.into_iter()
        .map(|(style_path, style_source)| Style {
            style_path,
            style_source,
        })
        .collect()
}

fn read(w: &Workspace, path: &str, key: &str, expected: Option<&Binding>) -> Value {
    let _ = omena_query::take_usage_support_ns();
    let start = Instant::now();
    let response = explain_omena_query(Explain::ClassUsage {
        workspace: w,
        style_path: path,
        symbol_name: key,
        expected,
    });
    let took = start.elapsed().as_nanos();
    let summary_ns = omena_query::take_usage_support_ns();
    json!({"response":response,"readUs":took/1000,"summaryNs":summary_ns,"binding":w.snapshot_binding()})
}

fn run(c: Case) -> Result<Value, String> {
    let start = Instant::now();
    let root = "/app";
    let sources = c
        .sources
        .into_iter()
        .map(|(source_path, source_source)| Source {
            language_id: if source_path.ends_with(".tsx") {
                "typescriptreact"
            } else if source_path.ends_with(".jsx") {
                "javascriptreact"
            } else if source_path.ends_with(".js") {
                "javascript"
            } else {
                "typescript"
            }
            .to_string(),
            source_path,
            source_source,
            provider_inputs: None,
        })
        .collect::<Vec<_>>();
    let mut transfer = Transfer {
        sources,
        package_manifests: vec![],
        resolution_inputs: Default::default(),
        settings: Default::default(),
        source_corpus_complete: c.closed,
    };
    let r = &mut transfer.resolution_inputs;
    r.bundler_path_mappings = c
        .aliases
        .into_iter()
        .map(|(pattern, target_path)| Alias {
            pattern,
            target_path,
        })
        .collect();
    r.tsconfig_path_mappings = c
        .paths
        .into_iter()
        .map(
            |(pattern, target_patterns)| omena_query::OmenaQueryTsconfigPathMappingV0 {
                base_path: root.into(),
                pattern,
                target_patterns,
            },
        )
        .collect();
    r.package_manifests = c
        .manifests
        .into_iter()
        .map(|(package_json_path, package_json_source)| {
            omena_query::OmenaQueryStylePackageManifestV0 {
                package_json_path,
                package_json_source,
            }
        })
        .collect();
    transfer.package_manifests.clone_from(&r.package_manifests);
    let files = styles(c.styles);
    let request = Request {
        workspace_root: root.to_string(),
    };
    let open = |f| {
        Workspace::open_source_snapshot(request.clone(), f, transfer.clone(), &Default::default())
            .map_err(|e| e.message)
    };
    let mut w = open(files.clone())?;
    let open_us = start.elapsed().as_micros();
    let query = |w: &Workspace, expected: Option<&Binding>| read(w, &c.query, &c.name, expected);
    let mut result = query(&w, c.expected.as_ref());
    let warm = query(&w, c.expected.as_ref());
    result["openUs"] = json!(open_us);
    result["warmUs"] = warm["readUs"].clone();
    result["parity"] = json!(warm["response"] == result["response"]);
    let r = &transfer.resolution_inputs;
    let index = reconstruct_omena_workspace_snapshot_sources_v0(
        root,
        &transfer.sources,
        &files,
        r,
        &Default::default(),
    )
    .map_err(|e| e.message)?;
    if let Some(target) = files.iter().find(|s| s.style_path == c.query) {
        let t = Instant::now();
        result["diagnostics"] = json!(unused(
            &c.query,
            &target.style_source,
            &files,
            &index,
            &transfer.package_manifests,
            None,
            &r.bundler_path_mappings,
            &r.tsconfig_path_mappings
        ));
        result["diagnosticsUs"] = json!(t.elapsed().as_micros());
    }
    let mut steps = Vec::new();
    for change in c.edits {
        let before = w.snapshot_binding().cloned();
        let next = styles(change);
        w.replace_style_sources(next.clone())
            .map_err(|e| e.message)?;
        steps.push(json!({"previous":query(&w,before.as_ref()),"current":query(&w,None),"fresh":query(&open(next)?,None)}));
    }
    result["steps"] = json!(steps);
    Ok(result)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for line in io::stdin().lock().lines() {
        let case = serde_json::from_str(&line?)?;
        println!("{}", run(case).unwrap_or_else(|e| json!({"error":e})));
    }
    Ok(())
}
