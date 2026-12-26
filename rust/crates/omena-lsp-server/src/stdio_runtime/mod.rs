use crate::workspace_index::trace_phase;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::ops::DerefMut;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;
#[cfg(feature = "salsa-style-diagnostics")]
use std::time::Instant;

type DelayedOutputHandles = Vec<JoinHandle<Result<(), String>>>;
#[cfg(feature = "parallel-style-diagnostics")]
type PendingTideRepublishSlot = Option<PendingTideRepublishApplyV0>;

#[cfg(not(feature = "parallel-style-diagnostics"))]
use crate::tide_workspace_republish_flush_effects;
use crate::{
    DiagnosticsPublishReceiptV0, LspExternalSifRefreshCacheStorageV0, LspExternalSifRefreshJobV0,
    LspExternalSifRefreshResultV0, LspLoopTurnV0, LspQueryDispatchV0, LspShellState,
    LspWorkspaceIndexCacheStorageV0, LspWorkspaceIndexJobV0, REACTIVE_SHADOW_ENV,
    ScheduledLspOutput, apply_deferred_external_sif_refresh_result,
    collect_deferred_external_sif_refresh_with_cache_storage, complete_dispatched_query_response,
    dispatched_query_internal_error_response, enable_deferred_external_sif_refresh,
    handle_lsp_message_scheduled_outputs_or_dispatch,
    prepare_background_workspace_index_cache_storage,
    prepare_background_workspace_index_continuation_job,
    prepare_deferred_external_sif_refresh_cache_storage, prepare_deferred_external_sif_refresh_job,
    resolve_dispatched_query_response, workspace_index_progress_end_output,
};
#[cfg(feature = "salsa-style-diagnostics")]
use crate::{LspDeferredDiagnosticsDispatchV0, OPTIMIZING_DIAGNOSTICS_DELAY_MS};
#[cfg(feature = "parallel-style-diagnostics")]
use crate::{
    TideWorkspaceRepublishItemV0, TideWorkspaceRepublishJobV0, TideWorkspaceRepublishResultV0,
    apply_tide_workspace_republish_item, collect_tide_workspace_republish_streaming,
    complete_tide_workspace_republish, prepare_tide_workspace_republish_job,
};

/// One dispatched-query lane: identical handler for the interactive and the
/// heavy lane — only the routing at the send site differs
/// (`dispatched_query_is_heavy`).
fn spawn_query_worker<W: Write + Send + 'static>(
    writer: Arc<Mutex<W>>,
    receiver: mpsc::Receiver<Box<LspQueryDispatchV0>>,
) -> JoinHandle<Result<(), String>> {
    thread::spawn(move || {
        while let Ok(dispatch) = receiver.recv() {
            // A resolver panic must not kill the worker (every queued
            // dispatch would go unanswered and the client would hang):
            // answer the panicked request with -32603 and keep serving.
            let computed_response = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                resolve_dispatched_query_response(&dispatch)
            }))
            .unwrap_or_else(|_| dispatched_query_internal_error_response(&dispatch));
            let response = complete_dispatched_query_response(&dispatch, computed_response);
            let Some(response) = response else {
                continue;
            };
            let mut writer = writer
                .lock()
                .map_err(|_| "stdout lock poisoned".to_string())?;
            write_lsp_response(writer.deref_mut(), &response).map_err(|error| error.to_string())?;
        }
        Ok(())
    })
}

#[cfg(test)]
fn run_stdio_server<R: BufRead + Send + 'static, W: Write + Send + 'static>(
    reader: R,
    writer: W,
) -> Result<(), Box<dyn std::error::Error>> {
    let state = LspShellState::default();
    run_stdio_server_with_state(reader, writer, state)
}

pub fn run_stdio_server_with_cache_dir<R: BufRead + Send + 'static, W: Write + Send + 'static>(
    reader: R,
    writer: W,
    cache_dir: Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut state = LspShellState::default();
    state.configure_standalone_cache_storage(cache_dir);
    run_stdio_server_with_state(reader, writer, state)
}

pub fn run_stdio_server_with_state<R: BufRead + Send + 'static, W: Write + Send + 'static>(
    mut reader: R,
    writer: W,
    mut state: LspShellState,
) -> Result<(), Box<dyn std::error::Error>> {
    enable_deferred_external_sif_refresh(&mut state);
    if std::env::var(REACTIVE_SHADOW_ENV).as_deref() == Ok("1") {
        state.enable_reactive_shadow_observer()?;
    }
    let writer = Arc::new(Mutex::new(writer));
    let coalescer = Arc::new(Mutex::new(ScheduledOutputCoalescer::default()));
    let mut delayed_outputs: Vec<JoinHandle<Result<(), String>>> = Vec::new();
    #[cfg(feature = "salsa-style-diagnostics")]
    let (diagnostics_sender, diagnostics_receiver) =
        mpsc::sync_channel::<DeferredDiagnosticsWorkV0>(256);
    #[cfg(feature = "salsa-style-diagnostics")]
    // The reverse graph is a complete snapshot. A single latest-value
    // slot avoids blocking a worker on a full return queue during drain.
    let latest_reverse_refresh = Arc::new(Mutex::new(None));
    // Worker threads answer read-only requests from loop-built copy-on-write
    // snapshots, so provider resolution does not stall every queued message.
    // Worker responses go to the shared writer directly,
    // never through the ScheduledOutputCoalescer: responses must never be
    // pruned (a pruned response hangs the client), and routing them through
    // `write_scheduled_lsp_output` at completion time would allocate coalescer
    // revisions in completion order (revision inversion: a slow stale result
    // could clobber a fresher publish). Server-side ordering caveat: a worker
    // response may interleave ahead of loop-queued notifications; the LSP
    // allows responses to be sent in any order relative to other messages —
    // what matters is that the response reflects the document state at
    // dispatch, which the loop-built snapshot guarantees.
    // Bounded so a pathological request flood degrades to the old blocking
    // loop behavior instead of queueing unbounded snapshots.
    let (query_sender, query_receiver) = mpsc::sync_channel::<Box<LspQueryDispatchV0>>(256);
    // HEAVY dispatch lane (codeLens + internal warmups): a codeLens
    // occurrence-index rebuild holds a worker for tens of seconds on a real
    // workspace; on a single lane every interactive hover / definition /
    // documentColor queued behind it (measured live: a 3ms documentColor
    // answered 20s after dispatch). Two lanes, same handler.
    let (heavy_query_sender, heavy_query_receiver) =
        mpsc::sync_channel::<Box<LspQueryDispatchV0>>(256);
    let (workspace_index_sender, workspace_index_receiver) =
        mpsc::channel::<(LspWorkspaceIndexJobV0, LspWorkspaceIndexCacheStorageV0)>();
    let (workspace_index_result_sender, workspace_index_result_receiver) =
        mpsc::channel::<crate::workspace_index::IndexBatch>();
    let (external_sif_refresh_sender, external_sif_refresh_receiver) = mpsc::channel::<(
        LspExternalSifRefreshJobV0,
        LspExternalSifRefreshCacheStorageV0,
    )>();
    let (external_sif_refresh_result_sender, external_sif_refresh_result_receiver) =
        mpsc::channel::<LspExternalSifRefreshResultV0>();
    let workspace_index_worker: JoinHandle<Result<(), String>> = thread::spawn(move || {
        while let Ok((job, cache_storage)) = workspace_index_receiver.recv() {
            trace_phase(job.revision, "started", job.pending_file_uris.len());
            let result = crate::workspace_index::collect_index_batch(&job, &cache_storage, false);
            trace_phase(job.revision, "ready", result.result.documents.len());
            workspace_index_result_sender
                .send(result)
                .map_err(|_| "workspace index result receiver dropped".to_string())?;
        }
        Ok(())
    });
    let external_sif_refresh_worker: JoinHandle<Result<(), String>> = thread::spawn(move || {
        while let Ok((job, cache_storage)) = external_sif_refresh_receiver.recv() {
            let result =
                collect_deferred_external_sif_refresh_with_cache_storage(job, cache_storage);
            external_sif_refresh_result_sender
                .send(result)
                .map_err(|_| "external SIF refresh result receiver dropped".to_string())?;
        }
        Ok(())
    });
    #[cfg(feature = "parallel-style-diagnostics")]
    let (tide_republish_job_sender, tide_republish_job_receiver) =
        mpsc::channel::<TideWorkspaceRepublishJobV0>();
    #[cfg(feature = "parallel-style-diagnostics")]
    let (tide_republish_result_sender, tide_republish_result_receiver) =
        mpsc::channel::<TideWorkspaceRepublishResultV0>();
    // rfcs#111 §8.5: the IdleLane executor — the wave runs off-loop against a
    // query snapshot; publish applies flow back and are pumped loop-side
    // under a per-tick chunk budget.
    #[cfg(feature = "parallel-style-diagnostics")]
    let tide_republish_worker: JoinHandle<Result<(), String>> = thread::spawn(move || {
        let sender = Mutex::new(tide_republish_result_sender);
        while let Ok(job) = tide_republish_job_receiver.recv() {
            collect_tide_workspace_republish_streaming(job, &|result| {
                sender
                    .lock()
                    .map(|sender| sender.send(result).is_ok())
                    .unwrap_or(false)
            });
        }
        Ok(())
    });
    let (input_sender, input_receiver) = mpsc::channel::<Result<Option<String>, String>>();
    let _input_reader = thread::spawn(move || {
        loop {
            match read_lsp_payload(&mut reader) {
                Ok(Some(payload)) => {
                    if input_sender.send(Ok(Some(payload))).is_err() {
                        break;
                    }
                }
                Ok(None) => {
                    let _ = input_sender.send(Ok(None));
                    break;
                }
                Err(error) => {
                    let _ = input_sender.send(Err(error.to_string()));
                    break;
                }
            }
        }
    });
    let query_worker: JoinHandle<Result<(), String>> =
        spawn_query_worker(Arc::clone(&writer), query_receiver);
    let heavy_query_worker: JoinHandle<Result<(), String>> =
        spawn_query_worker(Arc::clone(&writer), heavy_query_receiver);
    #[cfg(feature = "salsa-style-diagnostics")]
    let diagnostics_worker: JoinHandle<Result<(), String>> = {
        let writer = Arc::clone(&writer);
        let coalescer = Arc::clone(&coalescer);
        let latest_reverse_refresh = Arc::clone(&latest_reverse_refresh);
        let engine = state.workspace_engine.clone();
        thread::spawn(move || {
            let mut host = omena_query::OmenaQueryStyleMemoHostV0::with_engine(&engine);
            while let Ok(work) = diagnostics_receiver.recv() {
                if !lock_coalescer(&coalescer)
                    .is_current(work.dispatch.coalesce_key.as_str(), work.revision)
                {
                    continue;
                }
                let started_at = Instant::now();
                let notification = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    crate::resolve_deferred_diagnostics_notification_with_reverse_refresh(
                        &mut host,
                        &work.dispatch,
                    )
                }));
                let (notification, reverse_refresh) = notification
                    .map_err(|_| "deferred diagnostics computation panicked".to_string())?;
                if !lock_coalescer(&coalescer)
                    .is_current(work.dispatch.coalesce_key.as_str(), work.revision)
                {
                    continue;
                }
                let elapsed_millis = work.enqueued_at.elapsed().as_millis() as u64;
                crate::loop_trace!(
                    "diag-wave-done key={} elapsed_ms={}",
                    work.dispatch.coalesce_key,
                    started_at.elapsed().as_millis() as u64
                );
                let remaining_delay =
                    OPTIMIZING_DIAGNOSTICS_DELAY_MS.saturating_sub(elapsed_millis);
                if remaining_delay > 0 {
                    thread::sleep(Duration::from_millis(remaining_delay));
                }
                if !lock_coalescer(&coalescer)
                    .is_current(work.dispatch.coalesce_key.as_str(), work.revision)
                {
                    continue;
                }
                let receipt = work.dispatch.optimizing_publish_receipt(&notification);
                let mut writer = writer
                    .lock()
                    .map_err(|_| "stdout lock poisoned".to_string())?;
                if !lock_coalescer(&coalescer)
                    .is_current(work.dispatch.coalesce_key.as_str(), work.revision)
                {
                    drop(writer);
                    continue;
                }
                write_lsp_response_with_diagnostics_receipt(
                    writer.deref_mut(),
                    &notification,
                    receipt.as_ref(),
                )
                .map_err(|error| error.to_string())?;
                drop(writer);
                if let Some(refresh) = reverse_refresh {
                    let mut slot = latest_reverse_refresh
                        .lock()
                        .unwrap_or_else(|err| err.into_inner());
                    if slot
                        .as_ref()
                        .is_none_or(|prev: &crate::LspReverseDependencyRefreshV0| {
                            prev.revision <= refresh.revision
                                && prev.ledger_epoch <= refresh.ledger_epoch
                        })
                    {
                        *slot = Some(refresh);
                    }
                }
            }
            Ok(())
        })
    };

    let mut input_closed = false;
    let mut workspace_index_in_flight = 0usize;
    let mut external_sif_refresh_in_flight = 0usize;
    #[cfg(feature = "parallel-style-diagnostics")]
    let mut tide_republish_in_flight = 0usize;
    let mut last_workspace_status: Option<(usize, usize, bool, usize)> = None;
    let mut initialize_seen = false;
    #[cfg(feature = "parallel-style-diagnostics")]
    let mut tide_republish_apply: Option<PendingTideRepublishApplyV0> = None;
    #[cfg(feature = "parallel-style-diagnostics")]
    let mut last_client_message_at = Instant::now();
    loop {
        // All senders remain owned by this loop until the drain is over.
        // An earlier worker exit cannot be mistaken for a pending result.
        if workspace_index_worker.is_finished() || external_sif_refresh_worker.is_finished() {
            return Err("workspace worker exited before drain".into());
        }
        #[cfg(feature = "parallel-style-diagnostics")]
        if tide_republish_worker.is_finished() {
            return Err("Tide worker exited before drain".into());
        }
        #[cfg(feature = "salsa-style-diagnostics")]
        if diagnostics_worker.is_finished() {
            return Err("diagnostics worker exited before drain".into());
        }
        state.advance_tide_tick();
        drain_workspace_index_results(
            &mut state,
            &workspace_index_result_receiver,
            &workspace_index_sender,
            &mut workspace_index_in_flight,
            &writer,
            &coalescer,
            &mut delayed_outputs,
        )?;
        // An invalidated read may belong to JS or CSS. The style-only
        // republish cone would lose a source with an empty baseline.
        let stale = state.take_stale_diagnostic_uris();
        if !stale.is_empty() {
            let effects = crate::diagnostics_scheduler::diagnostics_effects_for_document_uris(
                &mut state,
                stale,
                cfg!(feature = "salsa-style-diagnostics"),
            );
            for output in effects.outputs {
                write_scheduled_lsp_output(&writer, &coalescer, output, &mut delayed_outputs)?;
            }
            #[cfg(feature = "salsa-style-diagnostics")]
            for d in effects.deferred_diagnostics {
                dispatch_deferred_diagnostics(&diagnostics_sender, &coalescer, d)?;
            }
        }
        drain_external_sif_refresh_results(
            &mut state,
            &external_sif_refresh_result_receiver,
            &mut external_sif_refresh_in_flight,
            &writer,
            &coalescer,
            &mut delayed_outputs,
            #[cfg(feature = "salsa-style-diagnostics")]
            &diagnostics_sender,
        )?;
        dispatch_external_sif_refresh_if_needed(
            &mut state,
            &external_sif_refresh_sender,
            &mut external_sif_refresh_in_flight,
        )?;
        #[cfg(feature = "parallel-style-diagnostics")]
        {
            let completed_tide = drain_and_pump_tide_republish(
                &mut state,
                &tide_republish_result_receiver,
                &mut tide_republish_in_flight,
                &mut tide_republish_apply,
                TideRepublishPumpIo {
                    writer: &writer,
                    coalescer: &coalescer,
                    delayed_outputs: &mut delayed_outputs,
                    #[cfg(feature = "salsa-style-diagnostics")]
                    diagnostics_sender: &diagnostics_sender,
                },
            )?;
            // Post-settle hover warmup (best-effort): the tide just
            // republished against a fresh committed graph, so warm the
            // Arc-shared hover substrate off-loop NOW — the user's first
            // hover afterwards lands on memo hits instead of paying the
            // substrate build interactively.
            if completed_tide && let Some(dispatch) = crate::hover_substrate_warmup_dispatch(&state)
            {
                // Heavy lane: a cold-substrate warmup is exactly the class
                // of compute the lane split keeps away from interactive
                // hovers (review finding: this send previously bypassed the
                // classifier and ran on the interactive worker).
                let _ = heavy_query_sender.try_send(dispatch);
            }
            let idle =
                input_closed || last_client_message_at.elapsed() >= Duration::from_millis(300);
            dispatch_tide_workspace_republish_if_needed(
                &mut state,
                &tide_republish_job_sender,
                &mut tide_republish_in_flight,
                idle,
            )?;
        }
        #[cfg(feature = "salsa-style-diagnostics")]
        apply_latest_reverse_refresh(&state, &latest_reverse_refresh);
        // Client status surface: one notification per REAL state transition
        // (indexing progress, settle, external-token count) — change-driven,
        // never tick-driven, and never before the initialize handshake (the
        // LSP forbids server traffic ahead of the initialize response).
        let (pending_files, indexed_documents, frontier_settled, external_sifs) =
            crate::workspace_status_snapshot(&state);
        #[cfg(feature = "parallel-style-diagnostics")]
        let tide_republish_busy = tide_republish_in_flight > 0 || tide_republish_apply.is_some();
        #[cfg(not(feature = "parallel-style-diagnostics"))]
        let tide_republish_busy = false;
        // A completed kernel flight may have handed a frame to a delayed
        // writer or a per-file fallback. Keep pumping through EOF. Check
        // invalidated reads after the last writer releases its reservation.
        reap_delayed_outputs(&mut delayed_outputs)?;
        let work_in_flight = workspace_index_in_flight != 0
            || external_sif_refresh_in_flight != 0
            || tide_republish_busy
            || !delayed_outputs.is_empty()
            || publications_pending(&state, &coalescer);
        let settled = frontier_settled && !work_in_flight;
        let workspace_status = (pending_files, indexed_documents, settled, external_sifs);
        if initialize_seen && last_workspace_status != Some(workspace_status) {
            last_workspace_status = Some(workspace_status);
            let mut writer_guard = writer
                .lock()
                .map_err(|_| "stdout lock poisoned".to_string())?;
            write_lsp_response(
                writer_guard.deref_mut(),
                &crate::workspace_status_notification(workspace_status),
            )
            .map_err(|error| error.to_string())?;
        }
        if input_closed {
            // Partial input coverage is terminal when the queues are drained.
            // It cannot be labelled settled or used to keep EOF spinning.
            let drained = crate::diagnostics_follow_up::workspace_republish_frontier_passed(&state)
                && !state.tide_republish_lane.has_demand()
                && !state.tide_republish_lane.in_flight();
            if !work_in_flight && (drained || pending_files > 0) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        let payload = match input_receiver.recv_timeout(Duration::from_millis(5)) {
            Ok(Ok(Some(payload))) => payload,
            Ok(Ok(None)) => {
                input_closed = true;
                continue;
            }
            Ok(Err(error)) => return Err(error.into()),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                input_closed = true;
                continue;
            }
        };
        #[cfg(feature = "parallel-style-diagnostics")]
        {
            last_client_message_at = Instant::now();
        }
        let message: serde_json::Value = serde_json::from_str(&payload)?;
        if message.get("method").and_then(serde_json::Value::as_str) == Some("initialize") {
            initialize_seen = true;
        }
        match handle_lsp_message_scheduled_outputs_or_dispatch(&mut state, message) {
            LspLoopTurnV0::DispatchQuery(dispatch) => {
                if crate::dispatched_query_is_heavy(&dispatch) {
                    heavy_query_sender
                        .send(dispatch)
                        .map_err(|_| "heavy query worker exited before shutdown")?;
                } else {
                    query_sender
                        .send(dispatch)
                        .map_err(|_| "query worker exited before shutdown")?;
                }
            }
            LspLoopTurnV0::Outputs(outputs) => {
                for output in outputs {
                    write_scheduled_lsp_output(&writer, &coalescer, output, &mut delayed_outputs)?;
                }
            }
            LspLoopTurnV0::OutputsAndDeferredDiagnostics {
                outputs,
                deferred_diagnostics,
                workspace_index_jobs,
            } => {
                for output in outputs {
                    write_scheduled_lsp_output(&writer, &coalescer, output, &mut delayed_outputs)?;
                }
                for job in workspace_index_jobs {
                    trace_phase(job.revision, "dispatch", job.pending_file_uris.len());
                    workspace_index_sender
                        .send((
                            job,
                            prepare_background_workspace_index_cache_storage(&state),
                        ))
                        .map_err(|_| "workspace index worker exited before shutdown")?;
                    workspace_index_in_flight = workspace_index_in_flight.saturating_add(1);
                }
                dispatch_external_sif_refresh_if_needed(
                    &mut state,
                    &external_sif_refresh_sender,
                    &mut external_sif_refresh_in_flight,
                )?;
                for dispatch in deferred_diagnostics {
                    #[cfg(feature = "salsa-style-diagnostics")]
                    dispatch_deferred_diagnostics(&diagnostics_sender, &coalescer, dispatch)?;
                    #[cfg(not(feature = "salsa-style-diagnostics"))]
                    {
                        let _ = dispatch;
                    }
                }
            }
        }
        if state.should_exit {
            input_closed = true;
        }
    }

    // Drain exactly like delayed_outputs: closing the channel lets the worker
    // finish every dispatched request before exiting, so shutdown/exit never
    // drops an in-flight hover/definition response.
    drain_workspace_index_results(
        &mut state,
        &workspace_index_result_receiver,
        &workspace_index_sender,
        &mut workspace_index_in_flight,
        &writer,
        &coalescer,
        &mut delayed_outputs,
    )?;
    drain_external_sif_refresh_results(
        &mut state,
        &external_sif_refresh_result_receiver,
        &mut external_sif_refresh_in_flight,
        &writer,
        &coalescer,
        &mut delayed_outputs,
        #[cfg(feature = "salsa-style-diagnostics")]
        &diagnostics_sender,
    )?;
    drop(query_sender);
    drop(heavy_query_sender);
    drop(workspace_index_sender);
    drop(external_sif_refresh_sender);
    #[cfg(feature = "parallel-style-diagnostics")]
    drop(tide_republish_job_sender);
    #[cfg(feature = "salsa-style-diagnostics")]
    drop(diagnostics_sender);
    workspace_index_worker
        .join()
        .map_err(|_| "workspace index worker panicked".to_string())?
        .map_err(|error| format!("workspace index worker failed: {error}"))?;
    external_sif_refresh_worker
        .join()
        .map_err(|_| "external SIF refresh worker panicked".to_string())?
        .map_err(|error| format!("external SIF refresh worker failed: {error}"))?;
    #[cfg(feature = "parallel-style-diagnostics")]
    tide_republish_worker
        .join()
        .map_err(|_| "tide republish worker panicked".to_string())?
        .map_err(|error| format!("tide republish worker failed: {error}"))?;
    query_worker
        .join()
        .map_err(|_| "query worker panicked".to_string())?
        .map_err(|error| format!("query worker failed: {error}"))?;
    heavy_query_worker
        .join()
        .map_err(|_| "heavy query worker panicked".to_string())?
        .map_err(|error| format!("heavy query worker failed: {error}"))?;
    #[cfg(feature = "salsa-style-diagnostics")]
    diagnostics_worker
        .join()
        .map_err(|_| "diagnostics worker panicked".to_string())?
        .map_err(|error| format!("diagnostics worker failed: {error}"))?;
    #[cfg(feature = "salsa-style-diagnostics")]
    apply_latest_reverse_refresh(&state, &latest_reverse_refresh);

    for handle in delayed_outputs {
        handle
            .join()
            .map_err(|_| "delayed LSP writer panicked".to_string())?
            .map_err(|error| format!("delayed LSP writer failed: {error}"))?;
    }
    // A worker can lose its publication race during the drain. No input
    // can change now: settle each surviving reader once on the final view.
    let stale = state.take_stale_diagnostic_uris();
    if !stale.is_empty() {
        let effects = crate::diagnostics_scheduler::diagnostics_effects_for_document_uris(
            &mut state, stale, false,
        );
        let mut sink = writer.lock().map_err(|_| "stdout lock poisoned")?;
        for output in effects.outputs {
            write_lsp_response_with_diagnostics_receipt(
                sink.deref_mut(),
                &output.value,
                output.diagnostics_publish_receipt.as_ref(),
            )?;
        }
    }
    Ok(())
}

/// Loop-side pending applies of one republish tide (rfcs#111 §8.5): pumped
/// a bounded chunk per tick so the loop never stalls behind a bulk apply.
#[cfg(feature = "parallel-style-diagnostics")]
struct PendingTideRepublishApplyV0 {
    generation: u64,
    items: std::collections::VecDeque<TideWorkspaceRepublishItemV0>,
    uncovered_uris: Vec<String>,
    final_chunk_seen: bool,
}

#[cfg(feature = "parallel-style-diagnostics")]
impl PendingTideRepublishApplyV0 {
    fn new(generation: u64) -> Self {
        Self {
            generation,
            items: std::collections::VecDeque::new(),
            uncovered_uris: Vec::new(),
            final_chunk_seen: false,
        }
    }

    fn push_chunk(&mut self, result: TideWorkspaceRepublishResultV0) {
        let Self {
            items,
            uncovered_uris,
            final_chunk_seen,
            ..
        } = self;
        items.extend(result.items);
        uncovered_uris.extend(result.uncovered_uris);
        *final_chunk_seen |= result.final_chunk;
    }

    fn pop_next_item(&mut self) -> Option<TideWorkspaceRepublishItemV0> {
        let Self { items, .. } = self;
        items.pop_front()
    }

    fn is_drained(&self) -> bool {
        self.final_chunk_seen && self.items.is_empty()
    }

    fn take_uncovered_uris(&mut self) -> Vec<String> {
        let Self { uncovered_uris, .. } = self;
        std::mem::take(uncovered_uris)
    }
}

#[cfg(feature = "parallel-style-diagnostics")]
const TIDE_REPUBLISH_APPLY_CHUNK: usize = 8;

#[cfg(feature = "parallel-style-diagnostics")]
fn dispatch_tide_workspace_republish_if_needed(
    state: &mut LspShellState,
    sender: &mpsc::Sender<TideWorkspaceRepublishJobV0>,
    in_flight: &mut usize,
    idle: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if *in_flight > 0 {
        return Ok(());
    }
    let Some(job) = prepare_tide_workspace_republish_job(state, idle) else {
        return Ok(());
    };
    sender
        .send(job)
        .map_err(|_| "tide republish worker exited before shutdown")?;
    *in_flight = in_flight.saturating_add(1);
    Ok(())
}

#[cfg(feature = "parallel-style-diagnostics")]
struct TideRepublishPumpIo<'a, W: Write + Send + 'static> {
    writer: &'a Arc<Mutex<W>>,
    coalescer: &'a Arc<Mutex<ScheduledOutputCoalescer>>,
    delayed_outputs: &'a mut DelayedOutputHandles,
    #[cfg(feature = "salsa-style-diagnostics")]
    diagnostics_sender: &'a mpsc::SyncSender<DeferredDiagnosticsWorkV0>,
}

#[cfg(feature = "parallel-style-diagnostics")]
fn drain_and_pump_tide_republish<W: Write + Send + 'static>(
    state: &mut LspShellState,
    receiver: &mpsc::Receiver<TideWorkspaceRepublishResultV0>,
    in_flight: &mut usize,
    pending: &mut PendingTideRepublishSlot,
    io: TideRepublishPumpIo<'_, W>,
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut completed_current_tide = false;
    while let Ok(result) = receiver.try_recv() {
        if result.final_chunk {
            *in_flight = in_flight.saturating_sub(1);
        }
        let current = state.tide_republish_lane.owns_flight(result.generation);
        if !current {
            // Disowned mid-wave: nothing to queue; completion for the stale
            // generation is a no-op on the lane and drops the leftovers.
            if result.final_chunk {
                let _ = complete_tide_workspace_republish(state, result.generation, Vec::new());
            }
            continue;
        }
        let active =
            pending.get_or_insert_with(|| PendingTideRepublishApplyV0::new(result.generation));
        active.push_chunk(result);
    }
    let mut completed: Option<(u64, Vec<String>)> = None;
    if let Some(active) = pending.as_mut() {
        let active_generation = active.generation;
        if !state.tide_republish_lane.owns_flight(active_generation) {
            // The settle window reopened while applies were pending: drop the
            // stale items — the reopened window's tide republishes their keys
            // and the publication order key forbids stale overwrites.
            completed = Some((active_generation, Vec::new()));
        } else {
            let mut applied = 0usize;
            while applied < TIDE_REPUBLISH_APPLY_CHUNK {
                let Some(item) = active.pop_next_item() else {
                    break;
                };
                for output in apply_tide_workspace_republish_item(state, item) {
                    write_scheduled_lsp_output(
                        io.writer,
                        io.coalescer,
                        output,
                        io.delayed_outputs,
                    )?;
                }
                applied = applied.saturating_add(1);
            }
            // Completion requires BOTH the final chunk and a drained queue:
            // a streaming wave trickles items across loop turns, and
            // completing on a momentarily-empty queue would clear the
            // lane's in-flight tide mid-stream — turning every subsequent
            // window reopen into a no-op (no disown, no abort, no demand
            // carry-over) while the wave keeps publishing against the
            // pre-reopen snapshot.
            if active.is_drained() {
                completed = Some((active_generation, active.take_uncovered_uris()));
            }
        }
    }
    if let Some((generation, uncovered_uris)) = completed {
        *pending = None;
        completed_current_tide = state.tide_republish_lane_generation() == generation;
        let effects = complete_tide_workspace_republish(state, generation, uncovered_uris);
        for output in effects.outputs {
            write_scheduled_lsp_output(io.writer, io.coalescer, output, io.delayed_outputs)?;
        }
        for dispatch in effects.deferred_diagnostics {
            #[cfg(feature = "salsa-style-diagnostics")]
            dispatch_deferred_diagnostics(io.diagnostics_sender, io.coalescer, dispatch)?;
            #[cfg(not(feature = "salsa-style-diagnostics"))]
            {
                let _ = dispatch;
            }
        }
    }
    Ok(completed_current_tide)
}

fn drain_workspace_index_results<W: Write + Send + 'static>(
    state: &mut LspShellState,
    receiver: &mpsc::Receiver<crate::workspace_index::IndexBatch>,
    sender: &mpsc::Sender<(LspWorkspaceIndexJobV0, LspWorkspaceIndexCacheStorageV0)>,
    in_flight: &mut usize,
    writer: &Arc<Mutex<W>>,
    coalescer: &Arc<Mutex<ScheduledOutputCoalescer>>,
    delayed_outputs: &mut DelayedOutputHandles,
) -> Result<(), Box<dyn std::error::Error>> {
    while let Ok(batch) = receiver.try_recv() {
        let result = &batch.result;
        let revision = result.revision;
        trace_phase(revision, "apply-start", result.documents.len());
        let progress_end = workspace_index_progress_end_output(result);
        let continuation_file_uris = result.pending_file_uris.clone();
        let is_exhausted = result.exhausted;
        let applied = crate::workspace_index::apply_index_batch(state, batch);
        trace_phase(
            revision,
            if applied { "applied" } else { "discarded" },
            state.document_count(),
        );
        *in_flight = in_flight.saturating_sub(1);
        if let Some(output) = progress_end {
            write_scheduled_lsp_output(writer, coalescer, output, delayed_outputs)?;
        }
        if applied && is_exhausted && !continuation_file_uris.is_empty() && !state.should_exit {
            let job =
                prepare_background_workspace_index_continuation_job(state, continuation_file_uris);
            trace_phase(job.revision, "dispatch", job.pending_file_uris.len());
            sender
                .send((job, prepare_background_workspace_index_cache_storage(state)))
                .map_err(|_| "workspace index worker exited before continuation")?;
            *in_flight = in_flight.saturating_add(1);
        }
    }
    Ok(())
}

fn drain_external_sif_refresh_results<W: Write + Send + 'static>(
    state: &mut LspShellState,
    receiver: &mpsc::Receiver<LspExternalSifRefreshResultV0>,
    in_flight: &mut usize,
    writer: &Arc<Mutex<W>>,
    coalescer: &Arc<Mutex<ScheduledOutputCoalescer>>,
    delayed_outputs: &mut DelayedOutputHandles,
    #[cfg(feature = "salsa-style-diagnostics")] diagnostics_sender: &mpsc::SyncSender<
        DeferredDiagnosticsWorkV0,
    >,
) -> Result<(), Box<dyn std::error::Error>> {
    // A worker emits a complete snapshot. Collapse a buffered burst of
    // cumulative snapshots with the same provenance before discharging the
    // one current flight. An obsolete generation cannot replace it.
    let mut latest: Option<LspExternalSifRefreshResultV0> = None;
    while let Ok(result) = receiver.try_recv() {
        *in_flight = in_flight.saturating_sub(1);
        if state.tide_sif_lane.owns_flight(result.generation)
            && (latest.is_none()
                || (result.stamp.footprint == crate::external_sif_loader::EXTERNAL_SIF_FOOTPRINT
                    && state.tide_ledger.is_current(&result.stamp)))
        {
            latest = Some(result);
        }
    }
    if let Some(result) = latest {
        apply_deferred_external_sif_refresh_result(state, result);
    }
    // Under the parallel wave feature the workspace republish flows through
    // the off-loop tide executor; other builds keep the loop-side per-file
    // deferred flush.
    #[cfg(not(feature = "parallel-style-diagnostics"))]
    {
        let effects = tide_workspace_republish_flush_effects(state);
        for output in effects.outputs {
            write_scheduled_lsp_output(writer, coalescer, output, delayed_outputs)?;
        }
        for dispatch in effects.deferred_diagnostics {
            #[cfg(feature = "salsa-style-diagnostics")]
            dispatch_deferred_diagnostics(diagnostics_sender, coalescer, dispatch)?;
            #[cfg(not(feature = "salsa-style-diagnostics"))]
            {
                let _ = dispatch;
            }
        }
    }
    #[cfg(feature = "parallel-style-diagnostics")]
    {
        let _ = (writer, coalescer, delayed_outputs);
        #[cfg(feature = "salsa-style-diagnostics")]
        let _ = diagnostics_sender;
    }
    Ok(())
}

fn dispatch_external_sif_refresh_if_needed(
    state: &mut LspShellState,
    sender: &mpsc::Sender<(
        LspExternalSifRefreshJobV0,
        LspExternalSifRefreshCacheStorageV0,
    )>,
    in_flight: &mut usize,
) -> Result<(), Box<dyn std::error::Error>> {
    if *in_flight > 0 {
        return Ok(());
    }
    let Some(job) = prepare_deferred_external_sif_refresh_job(state) else {
        return Ok(());
    };
    sender
        .send((
            job,
            prepare_deferred_external_sif_refresh_cache_storage(state),
        ))
        .map_err(|_| "external SIF refresh worker exited before shutdown")?;
    *in_flight = in_flight.saturating_add(1);
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[derive(Debug)]
struct DeferredDiagnosticsWorkV0 {
    dispatch: LspDeferredDiagnosticsDispatchV0,
    revision: u64,
    enqueued_at: Instant,
    _publication: PendingPublication,
}

#[cfg(feature = "salsa-style-diagnostics")]
fn apply_latest_reverse_refresh(
    state: &LspShellState,
    slot: &Mutex<Option<crate::LspReverseDependencyRefreshV0>>,
) {
    let latest = slot.lock().unwrap_or_else(|err| err.into_inner()).take();
    if let Some(refresh) = latest {
        crate::apply_reverse_dependency_refresh(state, &refresh);
    }
}

#[derive(Debug, Default)]
struct ScheduledOutputCoalescer {
    latest_revision_by_key: BTreeMap<String, u64>,
    outstanding: usize,
}

/// Reserves publication before queueing and releases after the writer
/// (including supersession, channel error and worker unwind).
#[derive(Debug)]
struct PendingPublication(Arc<Mutex<ScheduledOutputCoalescer>>);

impl PendingPublication {
    fn reserve(coalescer: &Arc<Mutex<ScheduledOutputCoalescer>>) -> Self {
        lock_coalescer(coalescer).outstanding += 1;
        Self(Arc::clone(coalescer))
    }
}

impl Drop for PendingPublication {
    fn drop(&mut self) {
        lock_coalescer(&self.0).outstanding -= 1;
    }
}

fn publications_pending(
    state: &LspShellState,
    coalescer: &Arc<Mutex<ScheduledOutputCoalescer>>,
) -> bool {
    lock_coalescer(coalescer).outstanding != 0
        || state.diagnostics_publish_digest_registry.has_stale_reads()
}

fn reap_delayed_outputs(handles: &mut DelayedOutputHandles) -> Result<(), String> {
    let mut index = 0;
    while index < handles.len() {
        if handles[index].is_finished() {
            handles
                .swap_remove(index)
                .join()
                .map_err(|_| "delayed LSP writer panicked".to_string())??;
        } else {
            index += 1;
        }
    }
    Ok(())
}

impl ScheduledOutputCoalescer {
    fn schedule(&mut self, key: &str) -> u64 {
        let entry = self
            .latest_revision_by_key
            .entry(key.to_string())
            .or_insert(0);
        *entry = entry.saturating_add(1);
        *entry
    }

    fn is_current(&self, key: &str, revision: u64) -> bool {
        self.latest_revision_by_key
            .get(key)
            .is_some_and(|latest_revision| *latest_revision == revision)
    }
}

fn read_lsp_payload<R: BufRead>(
    reader: &mut R,
) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let mut content_length: Option<usize> = None;

    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some(value) = trimmed.strip_prefix("Content-Length:") {
            content_length = Some(value.trim().parse::<usize>()?);
        }
    }

    let Some(length) = content_length else {
        return Err("missing Content-Length header".into());
    };
    let mut buffer = vec![0; length];
    reader.read_exact(&mut buffer)?;
    let payload = String::from_utf8(buffer)?;
    Ok(Some(payload))
}

fn write_lsp_response<W: Write>(
    writer: &mut W,
    response: &serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let body = serde_json::to_vec(response)?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()?;
    Ok(())
}

fn write_lsp_response_with_diagnostics_receipt<W: Write>(
    writer: &mut W,
    response: &serde_json::Value,
    receipt: Option<&DiagnosticsPublishReceiptV0>,
) -> Result<bool, Box<dyn std::error::Error>> {
    if receipt.is_some_and(|receipt| !receipt.should_deliver()) {
        return Ok(false);
    }
    write_lsp_response(writer, response)?;
    if let Some(receipt) = receipt {
        receipt.record_delivered();
    }
    Ok(true)
}

fn write_scheduled_lsp_output<W: Write + Send + 'static>(
    writer: &Arc<Mutex<W>>,
    coalescer: &Arc<Mutex<ScheduledOutputCoalescer>>,
    output: ScheduledLspOutput,
    delayed_outputs: &mut DelayedOutputHandles,
) -> Result<(), Box<dyn std::error::Error>> {
    let scheduled_revision = output
        .coalesce_key
        .as_ref()
        .map(|key| lock_coalescer(coalescer).schedule(key));

    if let Some(delay_millis) = output.delay_millis {
        let writer = Arc::clone(writer);
        let coalescer = Arc::clone(coalescer);
        let publication = PendingPublication::reserve(&coalescer);
        delayed_outputs.push(thread::spawn(move || {
            let _publication = publication;
            thread::sleep(Duration::from_millis(delay_millis));
            if let (Some(key), Some(revision)) = (output.coalesce_key.as_ref(), scheduled_revision)
                && !lock_coalescer(&coalescer).is_current(key, revision)
            {
                return Ok(());
            }
            let mut writer = writer
                .lock()
                .map_err(|_| "stdout lock poisoned".to_string())?;
            if let (Some(key), Some(revision)) = (output.coalesce_key.as_ref(), scheduled_revision)
                && !lock_coalescer(&coalescer).is_current(key, revision)
            {
                return Ok(());
            }
            write_lsp_response_with_diagnostics_receipt(
                writer.deref_mut(),
                &output.value,
                output.diagnostics_publish_receipt.as_ref(),
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
        }));
        return Ok(());
    }

    let mut writer = writer.lock().map_err(|_| "stdout lock poisoned")?;
    write_lsp_response_with_diagnostics_receipt(
        writer.deref_mut(),
        &output.value,
        output.diagnostics_publish_receipt.as_ref(),
    )
    .map(|_| ())
}

#[cfg(feature = "salsa-style-diagnostics")]
fn dispatch_deferred_diagnostics(
    sender: &mpsc::SyncSender<DeferredDiagnosticsWorkV0>,
    coalescer: &Arc<Mutex<ScheduledOutputCoalescer>>,
    dispatch: LspDeferredDiagnosticsDispatchV0,
) -> Result<(), Box<dyn std::error::Error>> {
    let revision = lock_coalescer(coalescer).schedule(dispatch.coalesce_key.as_str());
    crate::loop_trace!(
        "diag-dispatch key={} rev={}",
        dispatch.coalesce_key,
        revision
    );
    sender
        .send(DeferredDiagnosticsWorkV0 {
            dispatch,
            revision,
            enqueued_at: Instant::now(),
            _publication: PendingPublication::reserve(coalescer),
        })
        .map_err(|_| "diagnostics worker exited before shutdown".into())
}

fn lock_coalescer(
    coalescer: &Arc<Mutex<ScheduledOutputCoalescer>>,
) -> MutexGuard<'_, ScheduledOutputCoalescer> {
    coalescer.lock().unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
mod tests;
