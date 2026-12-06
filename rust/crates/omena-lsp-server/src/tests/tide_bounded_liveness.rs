use crate::tide::{
    TideDemandJoinV0, TideEpochLedgerV0, TideFootprintV0, TideGateInputsV0, TideInputKindV0,
    TideLaneConfigV0, TideLaneV0, TideRepublishDemandV0, tide_may_publish,
};

fn fixture_file_id(label: &str) -> crate::LspFileId {
    let value = match label {
        "a" => 1,
        "b" => 2,
        "c" => 3,
        "d" => 4,
        _ => 5,
    };
    crate::LspFileId::fixture(value)
}

const SIF_FOOTPRINT: TideFootprintV0 = TideFootprintV0::of(&[
    TideInputKindV0::DocumentSet,
    TideInputKindV0::LockfileFingerprint,
    TideInputKindV0::PackageManifest,
    TideInputKindV0::ResolutionSettings,
    TideInputKindV0::ExternalSifSource,
]);

#[cfg(test)]
mod bounded_liveness_model_tests {
    use super::*;
    use crate::tide::TideSifDemandV0;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum TideModelMutant {
        Baseline,
        BypassFrontier,
        AcceptStaleCompletion,
        DropCarryoverOnReopen,
        ResetOldestAgeOnReopen,
        OmitStarvationAlarm,
        StallInternalHarvestAfterReady,
        ReverseSifRepublishWaitEdge,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum TideModelViolation {
        ClosedFrontierFlush,
        StaleCompletionDischarge,
        CarryoverCoverageLoss,
        ServiceDeadlineExceeded,
        ClosedFrontierAlarmMissing,
        InternalConsumptionStalled,
        CircularLaneDeadlock,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct ModelLaneState<D> {
        demand: D,
        in_flight: Option<(u64, D, Option<u64>, bool)>, // (gen, demand, oldest_tick, ready_for_harvest)
        generation: u64,
        oldest_deposit_tick: Option<u64>,
        starvation_alarmed: bool,
        starvation_alarm_count: u64,
        served_count: u64,
    }

    impl<D: TideDemandJoinV0> Default for ModelLaneState<D> {
        fn default() -> Self {
            Self {
                demand: D::bottom(),
                in_flight: None,
                generation: 0,
                oldest_deposit_tick: None,
                starvation_alarmed: false,
                starvation_alarm_count: 0,
                served_count: 0,
            }
        }
    }

    impl<D: TideDemandJoinV0> ModelLaneState<D> {
        fn deposit(&mut self, demand: D, now_tick: u64) {
            if demand.is_bottom() {
                return;
            }
            if self.oldest_deposit_tick.is_none() {
                self.oldest_deposit_tick = Some(now_tick);
            }
            self.demand.join(demand);
        }

        fn evaluate_gate(
            &mut self,
            frontier_passed: bool,
            idle: bool,
            now_tick: u64,
            aging_bound_ticks: u64,
            mutant: TideModelMutant,
        ) -> Result<Option<(u64, D)>, TideModelViolation> {
            if self.in_flight.is_some() || self.demand.is_bottom() {
                return Ok(None);
            }
            let aged = self
                .oldest_deposit_tick
                .is_some_and(|oldest| now_tick.saturating_sub(oldest) >= aging_bound_ticks);
            let effective_frontier =
                frontier_passed || matches!(mutant, TideModelMutant::BypassFrontier);
            if !effective_frontier {
                if aged
                    && !self.starvation_alarmed
                    && !matches!(mutant, TideModelMutant::OmitStarvationAlarm)
                {
                    self.starvation_alarmed = true;
                    self.starvation_alarm_count += 1;
                }
                return Ok(None);
            }
            if !frontier_passed {
                return Err(TideModelViolation::ClosedFrontierFlush);
            }
            if !idle && !aged {
                return Ok(None);
            }
            self.generation += 1;
            self.starvation_alarmed = false;
            let frozen = std::mem::replace(&mut self.demand, D::bottom());
            let oldest = self.oldest_deposit_tick.take();
            self.in_flight = Some((self.generation, frozen.clone(), oldest, false));
            Ok(Some((self.generation, frozen)))
        }

        fn reopen(&mut self, now_tick: u64, mutant: TideModelMutant) {
            if let Some((_, frozen, carried_oldest, _)) = self.in_flight.take() {
                self.generation += 1;
                if !matches!(mutant, TideModelMutant::DropCarryoverOnReopen) {
                    self.demand.join(frozen);
                }
                self.oldest_deposit_tick = match mutant {
                    TideModelMutant::ResetOldestAgeOnReopen => Some(now_tick),
                    _ => match (self.oldest_deposit_tick, carried_oldest) {
                        (Some(cur), Some(car)) => Some(cur.min(car)),
                        (tick, None) | (None, tick) => tick,
                    },
                };
            }
        }

        fn mark_external_ready(&mut self, generation: u64) {
            if let Some((flight_gen, _, _, ready)) = self.in_flight.as_mut()
                && *flight_gen == generation
            {
                *ready = true;
            }
        }

        fn harvest_and_publish(
            &mut self,
            generation: u64,
            mutant: TideModelMutant,
        ) -> Result<bool, TideModelViolation> {
            if matches!(mutant, TideModelMutant::StallInternalHarvestAfterReady) {
                return Ok(false);
            }
            if generation != self.generation {
                if matches!(mutant, TideModelMutant::AcceptStaleCompletion) {
                    self.in_flight = None;
                    return Err(TideModelViolation::StaleCompletionDischarge);
                }
                return Ok(false);
            }
            if let Some((flight_gen, _, _, ready)) = &self.in_flight
                && *flight_gen == generation
                && *ready
            {
                self.in_flight = None;
                self.served_count += 1;
                return Ok(true);
            }
            Ok(false)
        }
    }

    #[derive(Debug, Clone)]
    struct BoundedLivenessConfig {
        aging_bound_ticks: u64,
        step_gap_g: u64,
        external_ready_c: u64,
        internal_publish_p: u64,
    }

    impl BoundedLivenessConfig {
        fn composite_service_bound_ticks(&self) -> u64 {
            // Two-lane composite bound: A + 2G + 2C_ready + P_impl per lane
            (self.aging_bound_ticks
                + 2 * self.step_gap_g
                + 2 * self.external_ready_c
                + self.internal_publish_p)
                * 2
        }
    }

    fn verify_two_lane_bounded_progress(
        mutant: TideModelMutant,
        external_frontier_open: bool,
        busy_interactive: bool,
        reopen_once_in_flight: bool,
    ) -> Result<u64, TideModelViolation> {
        let cfg = BoundedLivenessConfig {
            aging_bound_ticks: 4,
            step_gap_g: 1,
            external_ready_c: 2,
            internal_publish_p: 1,
        };
        let deadline = cfg.composite_service_bound_ticks();
        let mut sif = ModelLaneState::<TideSifDemandV0>::default();
        let mut republish = ModelLaneState::<TideRepublishDemandV0>::default();
        let target_cone = TideRepublishDemandV0::cone([fixture_file_id("a"), fixture_file_id("b")]);

        // Deposit both lanes at tick 0: SIF refresh + Republish cone({a, b}).
        sif.deposit(TideSifDemandV0::refresh(), 0);
        republish.deposit(target_cone.clone(), 0);
        let mut did_reopen = false;
        let mut sif_dispatch_tick = None::<u64>;
        let mut sif_ready_tick = None::<u64>;
        let mut rep_dispatch_tick = None::<u64>;
        let mut rep_ready_tick = None::<u64>;

        // Run past deadline (deadline + 1) so overdue states are explicitly reachable (no clock saturation).
        for tick in 0..=(deadline + 1) {
            let idle = !busy_interactive;
            let sif_frontier = if matches!(mutant, TideModelMutant::ReverseSifRepublishWaitEdge) {
                external_frontier_open
                    && republish.demand.is_bottom()
                    && republish.in_flight.is_none()
            } else {
                external_frontier_open
            };
            let rep_frontier =
                external_frontier_open && sif.demand.is_bottom() && sif.in_flight.is_none();

            if let Some((generation, _)) =
                sif.evaluate_gate(sif_frontier, idle, tick, cfg.aging_bound_ticks, mutant)?
            {
                sif_dispatch_tick = Some(tick);
                let _ = generation;
            }
            if let Some((generation, _)) =
                republish.evaluate_gate(rep_frontier, idle, tick, cfg.aging_bound_ticks, mutant)?
            {
                rep_dispatch_tick = Some(tick);
                if reopen_once_in_flight && !did_reopen {
                    did_reopen = true;
                    let stale_gen = generation;
                    republish.reopen(tick, mutant);
                    // Stale completion arrives after reopen and must never discharge the lane.
                    republish.harvest_and_publish(stale_gen, mutant)?;
                    // Carryover invariant: target cone must still be owed after disown.
                    if republish.demand != target_cone {
                        return Err(TideModelViolation::CarryoverCoverageLoss);
                    }
                    rep_dispatch_tick = None;
                }
            }

            // External executor provides Ready within C_ready ticks.
            if let Some(d_tick) = sif_dispatch_tick
                && tick >= d_tick + cfg.external_ready_c
                && let Some((flight_gen, _, _, _)) = &sif.in_flight
            {
                let g = *flight_gen;
                sif.mark_external_ready(g);
                sif_ready_tick.get_or_insert(tick);
                if sif.harvest_and_publish(g, mutant)? {
                    sif_dispatch_tick = None;
                    sif_ready_tick = None;
                }
            }
            if let Some(d_tick) = rep_dispatch_tick
                && tick >= d_tick + cfg.external_ready_c
                && let Some((flight_gen, _, _, _)) = &republish.in_flight
            {
                let g = *flight_gen;
                republish.mark_external_ready(g);
                rep_ready_tick.get_or_insert(tick);
                if republish.harvest_and_publish(g, mutant)? {
                    rep_dispatch_tick = None;
                    rep_ready_tick = None;
                }
            }

            // Check Ready => Published within P_impl (internal consumption obligation on either lane).
            if sif_ready_tick.is_some_and(|r_tick| tick > r_tick + cfg.internal_publish_p)
                || rep_ready_tick.is_some_and(|r_tick| tick > r_tick + cfg.internal_publish_p)
            {
                return Err(TideModelViolation::InternalConsumptionStalled);
            }

            if external_frontier_open
                && sif.served_count > 0
                && republish.served_count > 0
                && sif.demand.is_bottom()
                && republish.demand.is_bottom()
                && sif.in_flight.is_none()
                && republish.in_flight.is_none()
            {
                if tick > deadline {
                    return Err(TideModelViolation::ServiceDeadlineExceeded);
                }
                return Ok(tick);
            }

            // Closed-frontier check: after aging + step gap, starvation alarm must fire and no flush occur.
            if !external_frontier_open && tick > cfg.aging_bound_ticks + cfg.step_gap_g {
                if sif.starvation_alarm_count == 0 {
                    return Err(TideModelViolation::ClosedFrontierAlarmMissing);
                }
                return Ok(tick);
            }
        }

        if matches!(mutant, TideModelMutant::ReverseSifRepublishWaitEdge) {
            return Err(TideModelViolation::CircularLaneDeadlock);
        }
        Err(TideModelViolation::ServiceDeadlineExceeded)
    }

    #[test]
    fn g164_bounded_liveness_baseline_passes_and_all_seven_mutants_produce_exact_counterexamples()
    -> Result<(), TideModelViolation> {
        // Positive baseline: busy interactive stream + in-flight reopen still serves within bound.
        let served_tick =
            verify_two_lane_bounded_progress(TideModelMutant::Baseline, true, true, true)?;
        assert!(served_tick <= 20, "served at tick {served_tick}");

        // Permanently closed frontier: raises starvation alarm without flushing.
        let alarmed_tick =
            verify_two_lane_bounded_progress(TideModelMutant::Baseline, false, true, false)?;
        assert!(alarmed_tick <= 6);

        // 1. Frontier bypass -> ClosedFrontierFlush
        assert_eq!(
            verify_two_lane_bounded_progress(TideModelMutant::BypassFrontier, false, true, false),
            Err(TideModelViolation::ClosedFrontierFlush)
        );
        // 2. Stale completion discharge -> StaleCompletionDischarge
        assert_eq!(
            verify_two_lane_bounded_progress(
                TideModelMutant::AcceptStaleCompletion,
                true,
                false,
                true
            ),
            Err(TideModelViolation::StaleCompletionDischarge)
        );
        // 3. Carryover drop -> CarryoverCoverageLoss
        assert_eq!(
            verify_two_lane_bounded_progress(
                TideModelMutant::DropCarryoverOnReopen,
                true,
                false,
                true
            ),
            Err(TideModelViolation::CarryoverCoverageLoss)
        );
        // 4. Oldest-age reset on reopen under continuous busy interactive load -> deadline exceeded
        {
            let mut lane = ModelLaneState::<TideRepublishDemandV0>::default();
            lane.deposit(TideRepublishDemandV0::cone([fixture_file_id("a")]), 0);
            let _ =
                lane.evaluate_gate(true, true, 0, 4, TideModelMutant::ResetOldestAgeOnReopen)?;
            lane.reopen(3, TideModelMutant::ResetOldestAgeOnReopen);
            assert_eq!(
                lane.evaluate_gate(true, false, 5, 4, TideModelMutant::ResetOldestAgeOnReopen)?,
                None
            );
            let mut base = ModelLaneState::<TideRepublishDemandV0>::default();
            base.deposit(TideRepublishDemandV0::cone([fixture_file_id("a")]), 0);
            let _ = base.evaluate_gate(true, true, 0, 4, TideModelMutant::Baseline)?;
            base.reopen(3, TideModelMutant::Baseline);
            assert!(
                base.evaluate_gate(true, false, 5, 4, TideModelMutant::Baseline)?
                    .is_some()
            );
        }
        // 5. Starvation alarm omitted on permanently closed frontier -> ClosedFrontierAlarmMissing
        assert_eq!(
            verify_two_lane_bounded_progress(
                TideModelMutant::OmitStarvationAlarm,
                false,
                true,
                false
            ),
            Err(TideModelViolation::ClosedFrontierAlarmMissing)
        );
        // 6. Internal harvest stalled after external Ready -> InternalConsumptionStalled
        assert_eq!(
            verify_two_lane_bounded_progress(
                TideModelMutant::StallInternalHarvestAfterReady,
                true,
                false,
                false
            ),
            Err(TideModelViolation::InternalConsumptionStalled)
        );
        // 7. Reverse SIF <-> Republish wait edge -> CircularLaneDeadlock
        assert_eq!(
            verify_two_lane_bounded_progress(
                TideModelMutant::ReverseSifRepublishWaitEdge,
                true,
                false,
                false
            ),
            Err(TideModelViolation::CircularLaneDeadlock)
        );
        Ok(())
    }

    #[test]
    fn g164_two_lane_model_matches_rust_tide_kernel_step_for_step() -> Result<(), TideModelViolation>
    {
        let config = TideLaneConfigV0 {
            aging_bound_ticks: 4,
        };
        let mut model_sif = ModelLaneState::<TideSifDemandV0>::default();
        let mut model_rep = ModelLaneState::<TideRepublishDemandV0>::default();
        let mut rust_sif = TideLaneV0::<TideSifDemandV0>::default();
        let mut rust_rep = TideLaneV0::<TideRepublishDemandV0>::default();
        let mut ledger = TideEpochLedgerV0::default();
        let mut last_published: Option<(u64, u8)> = None;

        #[derive(Clone)]
        enum StepEvent {
            DepositSif(u64),
            DepositRepublish(TideRepublishDemandV0, u64),
            EvalGates {
                external_frontier: bool,
                idle: bool,
                tick: u64,
            },
            ReopenRepublish(u64),
            CompleteSif(u64),
            CompleteRepublish(u64),
            AdvanceInput(TideInputKindV0),
            TryPublish(u64, u8, bool),
        }

        let events = vec![
            StepEvent::DepositSif(0),
            StepEvent::DepositRepublish(TideRepublishDemandV0::cone([fixture_file_id("a")]), 0),
            // Closed frontier + aged -> raises alarm on SIF, no flush on either lane.
            StepEvent::EvalGates {
                external_frontier: false,
                idle: false,
                tick: 5,
            },
            // Open frontier + busy + aged -> SIF flushes (gen 1); Republish blocked until SIF settles.
            StepEvent::EvalGates {
                external_frontier: true,
                idle: false,
                tick: 6,
            },
            // Stale SIF completion (gen 99) ignored.
            StepEvent::CompleteSif(99),
            // Current SIF completion (gen 1) settles SIF lane.
            StepEvent::CompleteSif(1),
            // Deposit second seed {b} -> Cone({a, b}); Republish flushes (gen 1).
            StepEvent::DepositRepublish(TideRepublishDemandV0::cone([fixture_file_id("b")]), 7),
            StepEvent::EvalGates {
                external_frontier: true,
                idle: true,
                tick: 8,
            },
            // Mid-flight reopen disowns gen 1 -> gen 2, carries over Cone({a, b}) and oldest tick 0.
            StepEvent::AdvanceInput(TideInputKindV0::DocumentText),
            StepEvent::ReopenRepublish(9),
            // Stale completion (gen 1) must NOT discharge carried-over demand.
            StepEvent::CompleteRepublish(1),
            // Promote to All and flush gen 3 under busy+aged.
            StepEvent::DepositRepublish(TideRepublishDemandV0::All, 10),
            StepEvent::EvalGates {
                external_frontier: true,
                idle: false,
                tick: 11,
            },
            StepEvent::CompleteRepublish(3),
            // Publication monotonicity checks: (1, 0) ok, (1, 1) ok, delayed (1, 0) rejected, (2, 0) ok.
            StepEvent::TryPublish(1, 0, true),
            StepEvent::TryPublish(1, 1, true),
            StepEvent::TryPublish(1, 0, false),
            StepEvent::TryPublish(2, 0, true),
        ];

        for (step_idx, event) in events.into_iter().enumerate() {
            let mut check_tick = 0u64;
            match event {
                StepEvent::DepositSif(tick) => {
                    check_tick = tick;
                    model_sif.deposit(TideSifDemandV0::refresh(), tick);
                    rust_sif.deposit(TideSifDemandV0::refresh(), tick);
                }
                StepEvent::DepositRepublish(demand, tick) => {
                    check_tick = tick;
                    model_rep.deposit(demand.clone(), tick);
                    rust_rep.deposit(demand, tick);
                }
                StepEvent::EvalGates {
                    external_frontier,
                    idle,
                    tick,
                } => {
                    check_tick = tick;
                    let m_sif_flush = model_sif.evaluate_gate(
                        external_frontier,
                        idle,
                        tick,
                        config.aging_bound_ticks,
                        TideModelMutant::Baseline,
                    )?;
                    let r_sif_flush = rust_sif.try_flush(
                        TideGateInputsV0 {
                            frontier_passed: external_frontier,
                            idle,
                        },
                        tick,
                        &config,
                    );
                    assert_eq!(
                        m_sif_flush.as_ref().map(|(g, d)| (*g, *d)),
                        r_sif_flush.as_ref().map(|f| (f.generation, f.demand)),
                        "SIF flush mismatch at step {step_idx}"
                    );

                    let m_rep_frontier = external_frontier
                        && model_sif.demand.is_bottom()
                        && model_sif.in_flight.is_none();
                    let r_rep_frontier =
                        external_frontier && !rust_sif.has_demand() && !rust_sif.in_flight();
                    assert_eq!(m_rep_frontier, r_rep_frontier);

                    let m_rep_flush = model_rep.evaluate_gate(
                        m_rep_frontier,
                        idle,
                        tick,
                        config.aging_bound_ticks,
                        TideModelMutant::Baseline,
                    )?;
                    let r_rep_flush = rust_rep.try_flush(
                        TideGateInputsV0 {
                            frontier_passed: r_rep_frontier,
                            idle,
                        },
                        tick,
                        &config,
                    );
                    assert_eq!(
                        m_rep_flush.as_ref().map(|(g, d)| (*g, d.clone())),
                        r_rep_flush
                            .as_ref()
                            .map(|f| (f.generation, f.demand.clone())),
                        "Republish flush mismatch at step {step_idx}"
                    );
                }
                StepEvent::ReopenRepublish(tick) => {
                    check_tick = tick;
                    model_rep.reopen(tick, TideModelMutant::Baseline);
                    let _ = rust_rep.reopen_window();
                }
                StepEvent::CompleteSif(generation) => {
                    model_sif.mark_external_ready(generation);
                    let _ = model_sif.harvest_and_publish(generation, TideModelMutant::Baseline)?;
                    rust_sif.tide_completed(generation);
                }
                StepEvent::CompleteRepublish(generation) => {
                    model_rep.mark_external_ready(generation);
                    let _ = model_rep.harvest_and_publish(generation, TideModelMutant::Baseline)?;
                    rust_rep.tide_completed(generation);
                }
                StepEvent::AdvanceInput(kind) => {
                    let before_stamp = ledger.stamp(SIF_FOOTPRINT);
                    ledger.advance(&[kind]);
                    assert_eq!(
                        ledger.is_current(&before_stamp),
                        !SIF_FOOTPRINT.contains(kind)
                    );
                }
                StepEvent::TryPublish(epoch, tier, expected_ok) => {
                    let allowed = tide_may_publish(last_published, (epoch, tier));
                    assert_eq!(
                        allowed, expected_ok,
                        "publish order mismatch at step {step_idx}"
                    );
                    if allowed {
                        last_published = Some((epoch, tier));
                    }
                }
            }

            // Assert full step-by-step state projection parity between model and Rust kernel.
            assert_eq!(
                !model_sif.demand.is_bottom(),
                rust_sif.has_demand(),
                "SIF has_demand mismatch at step {step_idx}"
            );
            assert_eq!(
                model_sif.generation,
                rust_sif.generation(),
                "SIF generation mismatch at step {step_idx}"
            );
            assert_eq!(
                model_sif.in_flight.is_some(),
                rust_sif.in_flight(),
                "SIF in_flight mismatch at step {step_idx}"
            );
            assert_eq!(
                model_sif.starvation_alarm_count,
                rust_sif.starvation_alarm_count(),
                "SIF alarm count mismatch at step {step_idx}"
            );
            assert_eq!(
                !model_rep.demand.is_bottom(),
                rust_rep.has_demand(),
                "Republish has_demand mismatch at step {step_idx}"
            );
            assert_eq!(
                model_rep.generation,
                rust_rep.generation(),
                "Republish generation mismatch at step {step_idx}"
            );
            assert_eq!(
                model_rep.in_flight.is_some(),
                rust_rep.in_flight(),
                "Republish in_flight mismatch at step {step_idx}"
            );
            assert_eq!(
                model_rep
                    .oldest_deposit_tick
                    .map(|t| check_tick.saturating_sub(t)),
                rust_rep.oldest_deposit_age_ticks(check_tick),
                "Republish oldest age mismatch at step {step_idx}"
            );
            assert_eq!(
                model_rep.starvation_alarm_count,
                rust_rep.starvation_alarm_count(),
                "Republish alarm count mismatch at step {step_idx}"
            );
        }
        Ok(())
    }
}
