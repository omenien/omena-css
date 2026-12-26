//! Event replay from TLC, against the actual demand lanes, footprint ledger,
//! shell generation watch and publication order. The queue and physical wire
//! checks share these traces in stdio_runtime::tests.
use crate::tide::{
    TideDisownCauseV0, TideFootprintV0, TideGateInputsV0, TideInputKindV0 as Kind,
    TideLaneConfigV0, TideRepublishDemandV0 as Scope, TideSifDemandV0, tide_may_publish,
};
use serde_json::Value;
use std::sync::atomic::Ordering;

fn scope(label: &str) -> Result<Scope, String> {
    let a = crate::LspFileId::fixture(1);
    let b = crate::LspFileId::fixture(2);
    Ok(match label {
        "" => Scope::None,
        "a" => Scope::cone([a]),
        "ab" => Scope::cone([a, b]),
        "*ab" => Scope::All,
        _ => return Err(format!("unknown scope {label}")),
    })
}

#[test]
fn tide_r7_replays_tlc_steps_without_inferring_coverage_from_completion() -> Result<(), String> {
    let traces: Value = serde_json::from_str(include_str!("../../../../../tools/tide/replay.json"))
        .map_err(|err| err.to_string())?;
    let config = TideLaneConfigV0 {
        aging_bound_ticks: 2,
    };
    let mut count = 0;
    for (case, rows) in traces.as_object().ok_or("trace map")? {
        let mut shell = crate::LspShellState::default();
        let mut sif = "pending";
        let mut publish = "pending";
        let mut disowned = None;
        let mut index = 2;
        let mut queue = 0usize;
        let mut applied = 0;
        let mut frames = 0;
        let mut mark = None;
        for step in rows.as_array().ok_or("trace steps")? {
            count += 1;
            let event = step[0].as_str().ok_or("trace label")?;
            match event {
                "Init" => {
                    shell.tide_sif_lane.deposit(TideSifDemandV0::refresh(), 0);
                    shell.tide_republish_lane.deposit(scope("a")?, 0);
                }
                "Enlarge" => {
                    let new = if case == "cover-all" {
                        Scope::All
                    } else {
                        Scope::cone([crate::LspFileId::fixture(2)])
                    };
                    shell
                        .tide_republish_lane
                        .deposit(new.clone(), shell.tide_tick);
                    assert!(!shell.tide_republish_lane.deposit(new, shell.tide_tick));
                }
                "Unrelated" => {
                    shell.tide_ledger.advance(&[Kind::DiagnosticSettings]);
                }
                "SReady" => {
                    assert_eq!(sif, "running");
                    sif = "ready";
                }
                "RReady" => {
                    assert_eq!(publish, "running");
                    publish = "ready";
                }
                "ReopenSif" => {
                    disowned = Some((true, shell.tide_sif_lane.generation()));
                    shell.tide_sif_lane.reopen_window();
                    sif = "pending";
                }
                "Reopen" => {
                    disowned = Some((false, shell.tide_republish_lane_generation()));
                    shell.tide_reopen_republish_window(TideDisownCauseV0::all(Kind::DocumentText));
                    publish = "pending";
                    queue = 0;
                    applied = 0;
                }
                "LegacyReady" => {
                    let (is_sif, generation) = disowned.take().ok_or("obsolete flight")?;
                    if is_sif {
                        shell.tide_sif_lane.tide_completed(generation);
                    } else {
                        shell.tide_republish_lane.tide_completed(generation);
                    }
                }
                "TierAttempt" => {
                    let epoch = shell.tide_republish_lane_generation();
                    assert!(!tide_may_publish(Some((epoch, 1)), (epoch, 0)));
                    assert!(tide_may_publish(Some((epoch, 1)), (epoch + 1, 0)));
                }
                "Tick" => {
                    // Sample both frontiers on entry. Ready is external, but
                    // harvest, consumption and release are all local steps.
                    shell.workspace_index_pending_file_count = index;
                    let republish_frontier =
                        crate::diagnostics_follow_up::workspace_republish_frontier_passed(&shell);
                    if disowned.is_none() {
                        let input = TideGateInputsV0 {
                            frontier_passed: index == 0,
                            idle: true,
                        };
                        if shell
                            .tide_sif_lane
                            .try_flush(input, shell.tide_tick, &config)
                            .is_some()
                        {
                            sif = "running";
                            mark = Some(shell.tide_ledger.stamp(TideFootprintV0::of(&[
                                Kind::DocumentSet,
                                Kind::LockfileFingerprint,
                            ])));
                        } else if sif == "ready" {
                            assert!(
                                shell
                                    .tide_ledger
                                    .is_current(mark.as_ref().ok_or("SIF stamp")?)
                            );
                            shell
                                .tide_sif_lane
                                .tide_completed(shell.tide_sif_lane.generation());
                            sif = "done";
                        }
                        let input = TideGateInputsV0 {
                            frontier_passed: republish_frontier,
                            idle: false,
                        };
                        if let Some(job) =
                            shell
                                .tide_republish_lane
                                .try_flush(input, shell.tide_tick, &config)
                        {
                            shell
                                .tide_republish_gen_watch
                                .store(job.generation, Ordering::Relaxed);
                            publish = "running";
                        } else {
                            match publish {
                                "ready" => {
                                    queue = 9;
                                    publish = "pump";
                                }
                                "pump" => {
                                    let n = usize::min(queue, 8);
                                    applied += n;
                                    queue -= n;
                                    if queue == 0 {
                                        publish = "write";
                                    }
                                }
                                "write" => {
                                    frames = applied;
                                    shell
                                        .tide_republish_lane
                                        .tide_completed(shell.tide_republish_lane.generation());
                                    publish = "done";
                                }
                                _ => (),
                            }
                        }
                    }
                    shell.advance_tide_tick();
                    if case != "cover-alarm" {
                        index = index.saturating_sub(1);
                    }
                }
                _ => return Err(format!("unmapped TLC action {event}")),
            }
            let lane = &shell.tide_republish_lane;
            let msg = || format!("{case} {step}");
            assert_eq!(step[1], index, "{}", msg());
            assert_eq!(step[2], sif, "{}", msg());
            assert_eq!(step[3], publish, "{}", msg());
            assert_eq!(step[4], lane.generation(), "{}", msg());
            assert_eq!(
                step[5],
                shell.tide_republish_gen_watch.load(Ordering::Relaxed),
                "{}",
                msg()
            );
            assert_eq!(
                lane.pending_for_replay(),
                &scope(step[6].as_str().ok_or("trace label")?)?,
                "{}",
                msg()
            );
            if publish != "done" {
                assert_eq!(
                    lane.in_flight_demand().unwrap_or(&Scope::None),
                    &scope(step[7].as_str().ok_or("trace label")?)?,
                    "{}",
                    msg()
                );
            }
            assert_eq!(step[8], queue, "{}", msg());
            assert_eq!(step[9], applied, "{}", msg());
            assert_eq!(step[10], frames, "{}", msg());
            assert_eq!(
                step[11],
                shell.tide_sif_lane.starvation_alarm_count() > 0,
                "{}",
                msg()
            );
            assert_eq!(step[12], lane.starvation_alarm_count() > 0, "{}", msg());
            assert_eq!(step[13], disowned.is_some(), "{}", msg());
            assert_eq!(shell.tide_sif_lane.has_demand(), sif == "pending");
            assert_eq!(
                shell.tide_sif_lane.in_flight(),
                matches!(sif, "running" | "ready")
            );
            assert_eq!(
                lane.in_flight(),
                matches!(publish, "running" | "ready" | "pump" | "write")
            );
        }
    }
    assert_eq!(traces.as_object().ok_or("trace map")?.len(), 9);
    eprintln!("TLC event replay: {count} projections, no mismatches");
    Ok(())
}
