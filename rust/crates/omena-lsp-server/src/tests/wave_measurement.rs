//! Opt-in real scheduler experiment. No timing threshold on CI workers.
//! Compare the same immutable corpus with per-target and shared projections.
use super::diagnostics_outputs_for_document_uris_with_min_parallel_targets as dispatch;
use crate::{
    LspShellState, document_state::lsp_text_document_state, parallel_style_wave::measurement,
};
use serde_json::{Value, json};
use std::time::Instant;

fn enter(state: &mut LspShellState, uri: &str, body: String, root: Option<String>, version: i64) {
    state.insert_open_document_uri(uri);
    let source = lsp_text_document_state(
        uri.into(),
        root,
        if uri.ends_with(".scss") {
            "scss"
        } else {
            "css"
        }
        .into(),
        version,
        body,
        &Default::default(),
    );
    state.insert_document(uri, source);
}
fn generated(index: usize) -> (String, String) {
    (
        format!("file:///wave/f{index}.module.css"),
        format!("/* {index} */ .k{index} {{color:var(--missing-{index});}}"),
    )
}
fn corpus(name: &str) -> Result<Vec<(String, String)>, String> {
    if name != "repo" {
        return Ok((0..name.parse::<usize>().map_err(|e| e.to_string())?)
            .map(generated)
            .collect());
    }
    let manifest = std::env::var("OMENA_WAVE_MANIFEST").map_err(|e| e.to_string())?;
    let mut result = vec![];
    for row in std::fs::read_to_string(manifest)
        .map_err(|e| e.to_string())?
        .lines()
    {
        let (_, file) = row.split_once("  ").ok_or("bad input manifest")?;
        let input = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        result.push((format!("file:///wave/{file}"), input));
    }
    Ok(result)
}
fn render(state: &mut LspShellState, uris: &[String], mode: &'static str) -> Vec<Value> {
    measurement::select(Some(mode));
    dispatch(
        state,
        uris.to_vec(),
        if mode == "serial" { usize::MAX } else { 2 },
    )
    .into_iter()
    .map(|output| output.value)
    .collect()
}

#[test]
fn shared_gather_is_local_to_one_input_and_a_cancelled_wave_releases_its_readers()
-> Result<(), String> {
    for roots in [1, 2] {
        let mut state = LspShellState::default();
        let mut uris = Vec::new();
        for i in 0..6 {
            let root = format!("file:///wave-{}", i % roots);
            state
                .resolution
                .workspace_style_resolution_inputs
                .entry(root.clone())
                .or_default();
            let uri = format!("{root}/f{i}.module.css");
            enter(&mut state, &uri, generated(i).1, Some(root), 1);
            uris.push(uri);
        }
        let outputs = render(&mut state, &uris, "shared");
        let (gathers, _) = measurement::take();
        assert_eq!(gathers, if roots == 1 { 1 } else { 4 });
        assert_eq!(outputs, render(&mut state, &uris, "baseline"));
        assert_eq!(measurement::take().0, 6);
        assert_eq!(outputs, render(&mut state, &uris, "serial"));
        let watch = std::sync::atomic::AtomicU64::new(2);
        let abort = Some((&watch, 1));
        let cancelled = crate::parallel_style_wave::resolved_parallel_style_wave_targets_with_abort(
            &state, &uris, 2, abort,
        );
        assert!(cancelled.is_empty());
        assert_eq!(measurement::take().0, 0);
        enter(
            &mut state,
            &uris[0],
            ".changed { color: var(--new); }".into(),
            Some("file:///wave-0".into()),
            2,
        );
        let next = render(&mut state, &uris, "shared");
        assert_ne!(outputs, next);
        assert_eq!(next, render(&mut state, &uris, "serial"));
        measurement::select(None);
    }
    Ok(())
}

#[test]
#[ignore = "explicit paired wave study with a pinned input manifest"]
fn paired_wave_measurement() -> Result<(), String> {
    let mode = match std::env::var("OMENA_WAVE_ARM").as_deref() {
        Ok("baseline") => "baseline",
        Ok("shared") => "shared",
        Ok("pool") => "pool",
        Ok("serial") => "serial",
        _ => return Err("supply a wave arm".into()),
    };
    let name = std::env::var("OMENA_WAVE_SIZE").map_err(|e| e.to_string())?;
    let rows = corpus(&name)?;
    let mut state = LspShellState::default();
    let mut uris = vec![];
    let start = Instant::now();
    for (uri, body) in &rows {
        enter(&mut state, uri, body.clone(), None, 1);
        uris.push(uri.clone());
    }
    let setup = start.elapsed().as_nanos();
    for turn in 0..=3 {
        let before = Instant::now();
        let messages = render(&mut state, &uris, mode);
        let resolved = before.elapsed().as_nanos();
        let wire = serde_json::to_vec(&messages).map_err(|e| e.to_string())?;
        let total = before.elapsed().as_nanos();
        let (gathers, phases) = measurement::take();
        let hash = omena_sif::compute_omena_sif_leaf_hash_v1(&wire);
        let observation = json!({"case":name,"arm":mode,"documents":rows.len(),"turn":turn,"setup":setup,
            "wall":total,"resolve":resolved,"serialize":total-resolved,"gathers":gathers,"stages":phases,
            "messages":messages.len(),"bytes":wire.len(),"digest":hash.as_str()});
        eprintln!("OMENA_WAVE {observation}");
        if turn == 0
            && let Some(destination) = std::env::var_os("OMENA_WAVE_OUTPUT")
        {
            std::fs::write(destination, &wire).map_err(|e| e.to_string())?;
        }
    }
    measurement::select(None);
    Ok(())
}

#[test]
fn tide_groups_interleaved_roots_and_returns_versions_to_the_original_targets() -> Result<(), String>
{
    let mut state = LspShellState::default();
    crate::enable_deferred_external_sif_refresh(&mut state);
    let mut expected = std::collections::BTreeMap::new();
    for i in 0usize..12 {
        let root = format!("file:///group-{}", i % 2);
        state
            .resolution
            .workspace_style_resolution_inputs
            .entry(root.clone())
            .or_default();
        let uri = format!("{root}/f{i}.module.css");
        let version = i64::try_from(i).map_err(|e| e.to_string())? + 3;
        enter(&mut state, &uri, generated(i).1, Some(root), version);
        expected.insert(uri, (version, Value::Null));
    }
    for (uri, (_, diagnostics)) in &mut expected {
        *diagnostics = crate::resolve_style_diagnostics_for_uri(&state, uri);
    }
    let sif =
        crate::prepare_deferred_external_sif_refresh_job(&mut state).ok_or("no SIF demand")?;
    crate::apply_deferred_external_sif_refresh_result(
        &mut state,
        crate::collect_deferred_external_sif_refresh(sif),
    );
    state
        .tide_republish_lane
        .deposit(crate::tide::TideRepublishDemandV0::All, 0);
    let job =
        crate::prepare_tide_workspace_republish_job(&mut state, true).ok_or("no publication")?;
    assert_eq!(job.target_uris_for_test().len(), 12);
    let chunks = std::sync::Mutex::new(Vec::new());
    measurement::select(Some("shared"));
    crate::collect_tide_workspace_republish_streaming(job, &|c| {
        chunks.lock().is_ok_and(|mut v| {
            v.push(c);
            true
        })
    });
    let received = chunks.into_inner().map_err(|e| e.to_string())?;
    assert_eq!(received.iter().filter(|c| c.final_chunk).count(), 1);
    assert_eq!(measurement::take().0, 2);
    for chunk in received {
        assert!(chunk.uncovered_uris.is_empty());
        for item in chunk.items {
            let (version, diagnostics) = expected.remove(&item.uri).ok_or("unexpected target")?;
            assert_eq!(item.diagnostics, diagnostics);
            let published = crate::apply_tide_workspace_republish_item(&mut state, item);
            assert!(published.iter().any(|o| {
                o.value.pointer("/params/version").and_then(Value::as_i64) == Some(version)
            }));
        }
    }
    assert!(expected.is_empty());
    Ok(())
}
