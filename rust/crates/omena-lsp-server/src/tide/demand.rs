//! Demand lanes and settle gates (rfcs#111 §4.1, §9.6), lattice edition.
//!
//! A lane is an LVar cell (Kuper & Newton, FHPC 2013): its content is one
//! join-semilattice value, trigger sites DEPOSIT by least-upper-bound —
//! monotone, idempotent, commutative — and nothing else; whether, when, and
//! how often work executes is decided here, once, at gate evaluation. The
//! gate is a threshold read with two layers of strictly different authority
//! (rfcs#111 §7 I5):
//!
//! - the CORRECTNESS layer — frontier passage — is never overridable;
//! - the COURTESY layer — idleness — may be overridden by aging.
//!
//! If upstream genuinely never settles, not flushing is correct, and the
//! lane records a starvation alarm instead of forcing a flush.
//!
//! PER-EPOCH SCOPING ("Freeze After Writing", Kuper et al., POPL 2014): a
//! settle-window reopen is a retraction, which a pure LVar forbids. The
//! lattice is therefore scoped to one window: demands accumulate
//! monotonically within it, a flush freezes the accumulated value into an
//! in-flight tide, and a reopen JOINS that frozen value back into the new
//! window. Coverage owed can grow or carry over, never silently shrink —
//! previously the "a disowned tide's keys are re-covered" invariant leaned
//! on every deposit being the whole workspace; with cone-shaped demands the
//! carry-over makes it structural.

use std::collections::BTreeSet;

use crate::LspFileId;

/// One lane's demand vocabulary: a join-semilattice with a bottom element.
/// `join` must be idempotent, commutative, and associative; `deposit` and
/// the window carry-over both go through it.
pub trait TideDemandJoinV0: Clone + PartialEq {
    fn bottom() -> Self;
    fn is_bottom(&self) -> bool;
    fn join(&mut self, other: Self);
}

/// The SIF lane's demand: the two-point lattice — either a full external
/// SIF re-resolution is owed or nothing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TideSifDemandV0 {
    owed: bool,
}

impl TideSifDemandV0 {
    pub fn refresh() -> Self {
        Self { owed: true }
    }
}

impl TideDemandJoinV0 for TideSifDemandV0 {
    fn bottom() -> Self {
        Self { owed: false }
    }

    fn is_bottom(&self) -> bool {
        !self.owed
    }

    fn join(&mut self, other: Self) {
        self.owed |= other.owed;
    }
}

/// The republish lane's demand: the powerset lattice of seed paths with an
/// absorbing top. `Cone` carries SEEDS — the reverse-dependency closure is
/// taken at FLUSH time against the then-current committed graph, so a seed
/// deposited early still fans out over edges that appear before the flush.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TideRepublishDemandV0 {
    /// ⊥ — nothing owed.
    None,
    /// Republish the reverse-dependency cones of these seed paths.
    Cone(TideRepublishConeV0),
    /// ⊤ — the whole workspace.
    All,
}

/// Session-stable members of one republish cone. The IDs are never written
/// to disk: the persistent occurrence shards continue to key on canonical
/// storage URIs, while this collection lives only for the LSP session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TideRepublishConeV0 {
    pub members: BTreeSet<LspFileId>,
}

impl TideRepublishConeV0 {
    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }
}

/// The semantic input that reopened a republish settle window and the
/// portion of the workspace it can affect. An empty URI set is deliberately
/// not overloaded as "unknown": global inputs use `All`, while document-set
/// inputs carry the concrete documents whose membership changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TideDisownCauseV0 {
    pub(crate) kind: crate::tide::TideInputKindV0,
    pub(crate) affected: TideRepublishDemandV0,
}

impl TideDisownCauseV0 {
    pub(crate) fn all(kind: crate::tide::TideInputKindV0) -> Self {
        Self {
            kind,
            affected: TideRepublishDemandV0::All,
        }
    }

    pub(crate) fn for_file_ids(
        kind: crate::tide::TideInputKindV0,
        file_ids: impl IntoIterator<Item = LspFileId>,
    ) -> Self {
        Self {
            kind,
            affected: TideRepublishDemandV0::cone(file_ids),
        }
    }

    pub(crate) fn for_republish_demand(
        kind: crate::tide::TideInputKindV0,
        affected: TideRepublishDemandV0,
    ) -> Self {
        Self { kind, affected }
    }
}

#[derive(Debug)]
pub(crate) struct TideReopenV0 {
    pub(crate) generation: u64,
    pub(crate) disowned_cause: Option<TideDisownCauseV0>,
}

impl TideRepublishDemandV0 {
    pub fn cone(seeds: impl IntoIterator<Item = LspFileId>) -> Self {
        let seeds: BTreeSet<LspFileId> = seeds.into_iter().collect();
        if seeds.is_empty() {
            Self::None
        } else {
            Self::Cone(TideRepublishConeV0 { members: seeds })
        }
    }
}

impl TideDemandJoinV0 for TideRepublishDemandV0 {
    fn bottom() -> Self {
        Self::None
    }

    fn is_bottom(&self) -> bool {
        matches!(self, Self::None)
    }

    fn join(&mut self, other: Self) {
        *self = match (std::mem::replace(self, Self::None), other) {
            (Self::All, _) | (_, Self::All) => Self::All,
            (Self::None, other) => other,
            (current, Self::None) => current,
            (Self::Cone(mut seeds), Self::Cone(more)) => {
                seeds.members.extend(more.members);
                Self::Cone(seeds)
            }
        };
    }
}

/// Per-evaluation gate inputs, fed by the shell. The kernel never reads
/// clocks or channels itself.
#[derive(Debug, Clone, Copy)]
pub struct TideGateInputsV0 {
    /// Correctness layer: the upstream frontier for this lane has passed.
    pub frontier_passed: bool,
    /// Courtesy layer: no interactive work is pending.
    pub idle: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct TideLaneConfigV0 {
    /// Courtesy aging bound, in shell ticks. A demand older than this stops
    /// waiting for idleness — but never for the frontier.
    pub aging_bound_ticks: u64,
}

/// One gated flush: the lattice value frozen out of the lane, stamped with
/// the lane generation that executors re-check at item boundaries.
#[derive(Debug, PartialEq, Eq)]
pub struct TideFlushV0<D> {
    pub generation: u64,
    pub demand: D,
}

/// The frozen state of an in-flight tide: its lattice value plus the age of
/// its oldest deposit, both restored on a window reopen so carried-over
/// demand neither loses coverage nor gets a fresh (or ancient) age.
#[derive(Debug)]
struct TideInFlightV0<D> {
    demand: D,
    oldest_deposit_tick: Option<u64>,
}

#[derive(Debug)]
pub struct TideLaneV0<D: TideDemandJoinV0> {
    demand: D,
    /// The frozen in-flight tide. A window reopen joins it back into
    /// `demand` (per-epoch carry-over); a current-generation completion
    /// discharges it.
    in_flight: Option<TideInFlightV0<D>>,
    generation: u64,
    oldest_deposit_tick: Option<u64>,
    starvation_alarmed: bool,
    starvation_alarm_count: u64,
}

impl<D: TideDemandJoinV0> Default for TideLaneV0<D> {
    fn default() -> Self {
        Self {
            demand: D::bottom(),
            in_flight: None,
            generation: 0,
            oldest_deposit_tick: None,
            starvation_alarmed: false,
            starvation_alarm_count: 0,
        }
    }
}

impl<D: TideDemandJoinV0> TideLaneV0<D> {
    /// Monotone deposit: joins into the lane's lattice value. Returns
    /// whether the value actually grew.
    pub fn deposit(&mut self, demand: D, now_tick: u64) -> bool {
        if demand.is_bottom() {
            return false;
        }
        if self.oldest_deposit_tick.is_none() {
            self.oldest_deposit_tick = Some(now_tick);
        }
        let before = self.demand.clone();
        self.demand.join(demand);
        self.demand != before
    }

    #[cfg(test)]
    pub(crate) fn pending_for_replay(&self) -> &D {
        &self.demand
    }

    pub fn has_demand(&self) -> bool {
        !self.demand.is_bottom()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn owns_flight(&self, generation: u64) -> bool {
        self.in_flight.is_some() && self.generation == generation
    }

    pub fn in_flight(&self) -> bool {
        self.in_flight.is_some()
    }

    /// The demand the in-flight tide was flushed with, while it runs.
    /// Executors read it at completion to SHAPE follow-up work the same way
    /// the tide's own targets were shaped (cone vs corpus).
    pub fn in_flight_demand(&self) -> Option<&D> {
        self.in_flight.as_ref().map(|in_flight| &in_flight.demand)
    }

    pub fn starvation_alarm_count(&self) -> u64 {
        self.starvation_alarm_count
    }

    /// Age of the oldest un-flushed deposit in ticks, `None` while the lane
    /// is at bottom. Debug observability: an alarm count alone says
    /// starvation HAPPENED; the age says how far behind the lane is NOW,
    /// which is what "why hasn't this published yet?" needs.
    pub fn oldest_deposit_age_ticks(&self, now_tick: u64) -> Option<u64> {
        self.oldest_deposit_tick
            .map(|oldest| now_tick.saturating_sub(oldest))
    }

    /// Gate evaluation — the threshold read. Flushes at most one tide per
    /// settle window: while a tide is in flight or the lane is at bottom,
    /// this is a no-op regardless of gate inputs (I1). Aging can satisfy
    /// the courtesy layer, never the correctness layer; an aged demand
    /// behind a closed frontier raises the starvation alarm once per
    /// accumulation window (I5).
    pub fn try_flush(
        &mut self,
        inputs: TideGateInputsV0,
        now_tick: u64,
        config: &TideLaneConfigV0,
    ) -> Option<TideFlushV0<D>> {
        if self.in_flight.is_some() || self.demand.is_bottom() {
            return None;
        }
        let aged = self
            .oldest_deposit_tick
            .is_some_and(|oldest| now_tick.saturating_sub(oldest) >= config.aging_bound_ticks);
        if !inputs.frontier_passed {
            if aged && !self.starvation_alarmed {
                self.starvation_alarmed = true;
                self.starvation_alarm_count = self.starvation_alarm_count.saturating_add(1);
            }
            return None;
        }
        if !inputs.idle && !aged {
            return None;
        }
        self.generation = self.generation.saturating_add(1);
        self.starvation_alarmed = false;
        let demand = std::mem::replace(&mut self.demand, D::bottom());
        self.in_flight = Some(TideInFlightV0 {
            demand: demand.clone(),
            oldest_deposit_tick: self.oldest_deposit_tick.take(),
        });
        Some(TideFlushV0 {
            generation: self.generation,
            demand,
        })
    }

    /// Upstream input relevant to this lane changed while a tide was in
    /// flight: the settle window reopens. The running tide is disowned —
    /// its generation no longer matches, so the executor aborts at the next
    /// item boundary — and its frozen demand is JOINED back into the new
    /// window, so the coverage it owed is owed again (per-epoch carry-over;
    /// rfcs#111 §9.4). Returns the new generation for executors' gen-watch.
    pub fn reopen_window(&mut self) -> u64 {
        self.reopen_window_inner(None).generation
    }

    /// Production reopen with an attributed semantic-input cause. The lane
    /// returns that cause only when it actually disowned an in-flight tide;
    /// callers therefore cannot accidentally count harmless window probes as
    /// collisions.
    pub(crate) fn reopen_window_for_cause(&mut self, cause: TideDisownCauseV0) -> TideReopenV0 {
        self.reopen_window_inner(Some(cause))
    }

    fn reopen_window_inner(&mut self, cause: Option<TideDisownCauseV0>) -> TideReopenV0 {
        let disowned_cause = if let Some(disowned) = self.in_flight.take() {
            self.generation = self.generation.saturating_add(1);
            self.demand.join(disowned.demand);
            self.oldest_deposit_tick =
                match (self.oldest_deposit_tick, disowned.oldest_deposit_tick) {
                    (Some(current), Some(carried)) => Some(current.min(carried)),
                    (tick, None) | (None, tick) => tick,
                };
            cause
        } else {
            None
        };
        TideReopenV0 {
            generation: self.generation,
            disowned_cause,
        }
    }

    /// Executor completion for `generation`: discharges the frozen demand.
    /// Stale completions — a tide that was disowned by `reopen_window` —
    /// are ignored; their obligation already carried over.
    pub fn tide_completed(&mut self, generation: u64) {
        if generation == self.generation {
            self.in_flight = None;
        }
    }
}
