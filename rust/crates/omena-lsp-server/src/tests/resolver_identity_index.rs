#![cfg(all(feature = "parallel-style-diagnostics", feature = "test-support"))]

use super::*;

use crate::parallel_style_wave::resolved_parallel_style_wave_targets;
use omena_testkit::{InstrumentationSessionV0, with_instrumentation_session};

#[test]
fn resolver_identity_index_reuses_filesystem_generation_across_content_edits() -> TestResult {
    with_instrumentation_session(InstrumentationSessionV0::default(), || {
        let first_uri = "file:///workspace/src/Alpha.module.scss";
        let second_uri = "file:///workspace/src/Beta.module.scss";
        let mut state = LspShellState::default();

        open_style_document(&mut state, first_uri, 1, ".alpha { color: red; }");
        open_style_document(&mut state, second_uri, 1, ".beta { color: blue; }");

        omena_query::reset_omena_resolver_style_identity_cache_for_test();
        let document_uris = vec![first_uri.to_string(), second_uri.to_string()];
        assert_eq!(
            resolved_parallel_style_wave_targets(&state, document_uris.as_slice(), 2).len(),
            2
        );
        let first_index = resolver_identity_index_arc(&state)?;

        handle_lsp_message(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didChange",
                "params": {
                    "textDocument": {
                        "uri": first_uri,
                        "version": 2,
                    },
                    "contentChanges": [
                        {
                            "text": ".alpha { color: green; }",
                        },
                    ],
                },
            }),
        );
        assert_eq!(
            resolved_parallel_style_wave_targets(&state, document_uris.as_slice(), 2).len(),
            2
        );
        let after_content_edit = resolver_identity_index_arc(&state)?;
        // The rebuild witness is Arc POINTER identity, not the global build
        // counter: the counter is process-wide and other tests' waves bump
        // it concurrently (measured ~1/3 flake under parallel execution),
        // while a rebuild of THIS state's index always allocates a new Arc.
        assert!(
            std::sync::Arc::ptr_eq(&after_content_edit, &first_index),
            "content edits must not rebuild the filesystem identity index"
        );

        handle_lsp_message(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "method": "workspace/didChangeWatchedFiles",
                "params": {
                    "changes": [
                        {
                            "uri": second_uri,
                            "type": 2,
                        },
                    ],
                },
            }),
        );
        assert_eq!(
            resolved_parallel_style_wave_targets(&state, document_uris.as_slice(), 2).len(),
            2
        );
        let after_filesystem_event = resolver_identity_index_arc(&state)?;

        assert!(
            !std::sync::Arc::ptr_eq(&after_filesystem_event, &first_index),
            "filesystem events must rebuild the filesystem identity index"
        );
        // "Exactly once" per generation stays pinned by
        // `construction_work_scales_with_style_path_count`, whose counter
        // window is a single wave call; this test's window spanned whole
        // LSP message turns, which is where the raced reads landed.
        Ok(())
    })
}

#[test]
fn resolver_identity_index_construction_work_scales_with_style_path_count() -> TestResult {
    with_instrumentation_session(InstrumentationSessionV0::default(), || {
        let baseline = read_resolver_identity_index_baseline()?;
        let small =
            identity_index_construction_counts_for_style_corpus(baseline.small_style_path_count)?;
        let large =
            identity_index_construction_counts_for_style_corpus(baseline.large_style_path_count)?;

        assert_eq!(
            small.0, baseline.index_build_count_per_generation,
            "a production wave should construct one filesystem identity index"
        );
        assert_eq!(
            large.0, baseline.index_build_count_per_generation,
            "a larger production wave should still construct one filesystem identity index"
        );
        let allowed_large_work = small
            .1
            .saturating_mul(baseline.construction_work_multiplier_numerator)
            .checked_div(baseline.construction_work_multiplier_denominator)
            .ok_or_else(|| std::io::Error::other("invalid resolver identity baseline divisor"))?
            .saturating_add(baseline.construction_work_epsilon);
        assert!(
            large.1 <= allowed_large_work,
            "identity index construction work should scale with path count: small={small:?} large={large:?} allowed_large_work={allowed_large_work}"
        );
        Ok(())
    })
}

struct ResolverIdentityIndexBaseline {
    small_style_path_count: usize,
    large_style_path_count: usize,
    index_build_count_per_generation: usize,
    construction_work_multiplier_numerator: usize,
    construction_work_multiplier_denominator: usize,
    construction_work_epsilon: usize,
}

fn read_resolver_identity_index_baseline()
-> Result<ResolverIdentityIndexBaseline, Box<dyn std::error::Error>> {
    let baseline_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("baselines")
        .join("resolver-identity-index-baseline-v0.json");
    let baseline: serde_json::Value =
        serde_json::from_str(std::fs::read_to_string(baseline_path)?.as_str())?;
    Ok(ResolverIdentityIndexBaseline {
        small_style_path_count: baseline_usize(&baseline, "smallStylePathCount")?,
        large_style_path_count: baseline_usize(&baseline, "largeStylePathCount")?,
        index_build_count_per_generation: baseline_usize(
            &baseline,
            "indexBuildCountPerGeneration",
        )?,
        construction_work_multiplier_numerator: baseline_usize(
            &baseline,
            "constructionWorkMultiplierNumerator",
        )?,
        construction_work_multiplier_denominator: baseline_usize(
            &baseline,
            "constructionWorkMultiplierDenominator",
        )?,
        construction_work_epsilon: baseline_usize(&baseline, "constructionWorkEpsilon")?,
    })
}

fn baseline_usize(
    baseline: &serde_json::Value,
    key: &'static str,
) -> Result<usize, Box<dyn std::error::Error>> {
    baseline
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| std::io::Error::other(format!("missing {key}")))?
        .try_into()
        .map_err(Into::into)
}

fn open_style_document(state: &mut LspShellState, uri: &str, version: i64, text: &str) {
    handle_lsp_message(
        state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": uri,
                    "languageId": "scss",
                    "version": version,
                    "text": text,
                },
            },
        }),
    );
}

fn identity_index_construction_counts_for_style_corpus(
    style_count: usize,
) -> Result<(usize, usize), Box<dyn std::error::Error>> {
    let mut state = LspShellState::default();
    let mut uris = Vec::new();
    for index in 0..style_count {
        let uri = format!("file:///workspace/src/Style{index}.module.scss");
        let text = format!(".style{index} {{ color: red; }}");
        open_style_document(&mut state, uri.as_str(), 1, text.as_str());
        uris.push(uri);
    }
    omena_query::reset_omena_resolver_style_identity_cache_for_test();
    assert_eq!(
        resolved_parallel_style_wave_targets(&state, uris.as_slice(), 2).len(),
        style_count
    );
    Ok((
        omena_query::omena_resolver_style_identity_index_build_count_for_test(),
        omena_query::omena_resolver_style_identity_index_build_work_count_for_test(),
    ))
}

/// Returns a LIVE clone of the memo's index Arc. Identity comparisons must
/// hold the previous Arc alive across the event under test: comparing raw
/// addresses across a drop boundary is an ABA trap — the allocator can
/// hand the rebuilt index the freed index's address (observed as a flaky
/// spurious pointer-equality after watched-file rebuilds).
fn resolver_identity_index_arc(
    state: &LspShellState,
) -> Result<
    std::sync::Arc<omena_query::OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    Box<dyn std::error::Error>,
> {
    let memo = state.resolver_identity_index_memo_lock();
    let index = memo
        .as_ref()
        .ok_or_else(|| std::io::Error::other("missing resolver identity index memo"))?;
    Ok(std::sync::Arc::clone(&index.index))
}

#[test]
fn sass_graph_identity_cost_is_per_inventory_not_per_import_or_projection() -> TestResult {
    use omena_query::{
        OmenaQueryStyleMemoHostV0, OmenaQueryStyleSourceInputV0,
        omena_resolver_style_identity_index_build_count_for_test as builds,
        omena_resolver_style_identity_index_build_work_count_for_test as work,
    };
    with_instrumentation_session(InstrumentationSessionV0::default(), || {
        for count in [4, 64] {
            let mut host = OmenaQueryStyleMemoHostV0::new();
            let mut sources = (0..count)
                .map(|index| OmenaQueryStyleSourceInputV0 {
                    style_path: format!("file:///workspace/styles/Subject{index}.module.scss"),
                    style_source: "@use './tone' as t;\n.a { color: t.$tone }".to_owned(),
                })
                .collect::<Vec<_>>();
            let provider = "file:///workspace/styles/_tone.scss";
            sources.push(OmenaQueryStyleSourceInputV0 {
                style_path: provider.to_owned(),
                style_source: "$tone: red;".to_owned(),
            });
            let inputs = omena_query::OmenaQueryStyleResolutionInputsV0::default();
            let start = (builds(), work());
            let first = host
                .workspace_revision_selector(&sources, &[], &[], &[], &inputs)
                .ok_or("missing selector")?;
            let graph = first.sass_module_cross_file_resolution().clone();
            assert_eq!(graph.resolved_module_edge_count, count);
            assert!(
                graph
                    .edges
                    .iter()
                    .all(|edge| edge.resolved_style_path.as_deref() == Some(provider))
            );
            let observed = (builds() - start.0, work() - start.1);
            eprintln!(
                "{count} origins: builds={} paths={}",
                observed.0, observed.1
            );
            assert_eq!(observed, (1, 2 * sources.len()));
            // An unrelated filesystem event must not relabel this graph.
            omena_query::invalidate_omena_resolver_style_identity_cache();
            let repeated = host
                .workspace_revision_selector(&sources, &[], &[], &[], &inputs)
                .ok_or("unchanged selector")?;
            assert_eq!(first.snapshot_id(), repeated.snapshot_id());
            assert_eq!(builds() - start.0, 1);
            // Same paths but a different edge. An index tied to the source
            // text would rebuild; a whole-graph cache would miss the change.
            sources[0].style_source = "@use './new' as t;".to_owned();
            let next = host
                .workspace_revision_selector(&sources, &[], &[], &[], &inputs)
                .ok_or("edited selector")?;
            assert_eq!(
                next.sass_module_cross_file_resolution()
                    .unresolved_module_edge_count,
                1
            );
            assert_eq!(builds() - start.0, 1);
            sources.push(OmenaQueryStyleSourceInputV0 {
                style_path: "file:///workspace/styles/_new.scss".to_owned(),
                style_source: "$tone: blue;".to_owned(),
            });
            let latest = host
                .workspace_revision_selector(&sources, &[], &[], &[], &inputs)
                .ok_or("extended selector")?;
            assert_eq!(
                latest
                    .sass_module_cross_file_resolution()
                    .resolved_module_edge_count,
                count
            );
            assert_eq!(builds() - start.0, 2);
            assert_eq!(first.sass_module_cross_file_resolution(), &graph);
        }
        Ok(())
    })
}

#[cfg(unix)]
#[test]
fn sass_graph_revalidates_absent_peers_and_link_targets_before_a_noop_commit() -> TestResult {
    use omena_query::{
        OmenaQueryStyleMemoHostV0, OmenaQueryStyleSourceInputV0,
        invalidate_omena_resolver_style_identity_cache as invalidate,
    };
    use std::os::unix::fs::symlink;

    let root = std::env::temp_dir().join(format!(
        "omena-graph-owner-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    fs::create_dir(&root)?;
    let root = fs::canonicalize(root)?;
    let link = root.join("_tone.scss");
    let make = |name: &str, text: &str| OmenaQueryStyleSourceInputV0 {
        style_path: root.join(name).to_string_lossy().into_owned(),
        style_source: text.to_owned(),
    };
    let mut sources = [
        make("App.module.scss", "@use './tone' as t;"),
        make("_red.scss", "$tone: red;"),
        make("_blue.scss", "$tone: blue;"),
    ];
    for source in &sources {
        fs::write(&source.style_path, &source.style_source)?;
    }
    let select = |host: &mut OmenaQueryStyleMemoHostV0, inputs: &[OmenaQueryStyleSourceInputV0]| {
        host.workspace_revision_selector(inputs, &[], &[], &[], &Default::default())
            .ok_or_else(|| std::io::Error::other("missing selector"))
    };
    let mut host = OmenaQueryStyleMemoHostV0::new();
    invalidate();
    let absent = select(&mut host, &sources)?;
    assert_eq!(
        absent
            .sass_module_cross_file_resolution()
            .unresolved_module_edge_count,
        1
    );
    symlink("_red.scss", &link)?;
    invalidate();
    let red = select(&mut host, &sources)?;
    let original = red.sass_module_cross_file_resolution().clone();
    assert_ne!(absent.snapshot_id(), red.snapshot_id());
    assert_eq!(
        original.edges[0].resolved_style_path.as_ref(),
        Some(&sources[1].style_path)
    );

    // The second commit can inherit an already-green resolution query.
    // Its (unread on this call) dependency must survive the text edit.
    sources[2].style_source.push_str("\n$secondary: navy;");
    let edited = select(&mut host, &sources)?;
    assert_eq!(edited.sass_module_cross_file_resolution(), &original);
    fs::remove_file(&link)?;
    symlink("_blue.scss", &link)?;
    invalidate();
    let blue = select(&mut host, &sources)?;
    assert_ne!(blue.snapshot_id(), edited.snapshot_id());
    assert_eq!(
        blue.sass_module_cross_file_resolution().edges[0]
            .resolved_style_path
            .as_ref(),
        Some(&sources[2].style_path)
    );
    assert_eq!(
        blue.sass_module_cross_file_resolution(),
        select(&mut OmenaQueryStyleMemoHostV0::new(), &sources)?
            .sass_module_cross_file_resolution()
    );
    // The target still agrees but the chain also participates in the result.
    fs::remove_file(&link)?;
    symlink(&sources[2].style_path, &link)?;
    invalidate();
    let absolute = select(&mut host, &sources)?;
    assert_ne!(absolute.snapshot_id(), blue.snapshot_id());
    assert!(
        absolute.sass_module_cross_file_resolution().edges[0]
            .symlink_chain_links
            .iter()
            .any(|link| link.target_was_absolute && link.target_path == sources[2].style_path)
    );
    fs::remove_file(&link)?;
    invalidate();
    assert_eq!(
        select(&mut host, &sources)?.sass_module_cross_file_resolution(),
        absent.sass_module_cross_file_resolution()
    );
    assert_eq!(red.sass_module_cross_file_resolution(), &original);
    fs::remove_dir_all(&root)?;
    Ok(())
}
