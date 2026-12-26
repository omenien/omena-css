#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed measurement or missing fixture witness must abort the test"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use omena_transform_cst::{
    IrEditRegionV0, IrNodeIdV0, IrNodeKindV0, IrTargetV0, IrTransactionV0, StyleDialect,
    TransformIrV0, lower_transform_ir_from_source, materialize_transform_ir_printed_source,
};
use serde::Serialize;

// Requested Rust allocation sizes on this test thread, not usable sizes, RSS,
// parser cache attribution, or other threads. The complete build/issue/drop
// phase is tracked. Holder deltas subtract only their measured Vec capacity;
// no Arc layout, allocator usable-size or process-global attribution is assumed.
#[derive(Clone, Copy, Default, Serialize)]
struct Allocations {
    allocated_bytes: usize,
    released_bytes: usize,
    allocation_calls: usize,
    release_calls: usize,
    reallocation_calls: usize,
    overflowed: bool,
}

impl Allocations {
    fn live_bytes(self) -> i128 {
        self.allocated_bytes as i128 - self.released_bytes as i128
    }
}

thread_local! {
    static ALLOCATIONS: Cell<Option<Allocations>> = const { Cell::new(None) };
}

fn add_count(value: &mut usize, delta: usize, overflowed: &mut bool) {
    match value.checked_add(delta) {
        Some(next) => *value = next,
        None => {
            *value = usize::MAX;
            *overflowed = true;
        }
    }
}

fn record(allocated: usize, released: usize, allocations: usize, releases: usize, reallocs: usize) {
    let _ = ALLOCATIONS.try_with(|cell| {
        if let Some(mut value) = cell.get() {
            add_count(&mut value.allocated_bytes, allocated, &mut value.overflowed);
            add_count(&mut value.released_bytes, released, &mut value.overflowed);
            add_count(
                &mut value.allocation_calls,
                allocations,
                &mut value.overflowed,
            );
            add_count(&mut value.release_calls, releases, &mut value.overflowed);
            add_count(
                &mut value.reallocation_calls,
                reallocs,
                &mut value.overflowed,
            );
            cell.set(Some(value));
        }
    });
}

struct ObservedSystem;

// The only unsafe code in this test forwards each original pointer/layout to
// System. It neither dereferences allocations nor logs/allocates/panics in the
// hook. Successful realloc accounts for the old released and new requested size.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for ObservedSystem {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            record(layout.size(), 0, 1, 0, 0);
        }
        pointer
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc_zeroed(layout) };
        if !pointer.is_null() {
            record(layout.size(), 0, 1, 0, 0);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) };
        record(0, layout.size(), 0, 1, 0);
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let replacement = unsafe { System.realloc(pointer, layout, new_size) };
        if !replacement.is_null() {
            record(new_size, layout.size(), 1, 1, 1);
        }
        replacement
    }
}

#[global_allocator]
static ALLOCATOR: ObservedSystem = ObservedSystem;

struct Measurement;

impl Measurement {
    fn start() -> Self {
        ALLOCATIONS.with(|cell| {
            assert!(cell.get().is_none());
            cell.set(Some(Allocations::default()));
        });
        Self
    }

    fn snapshot(&self) -> Allocations {
        ALLOCATIONS.with(|cell| cell.get().expect("active measurement"))
    }

    fn finish(self) -> Allocations {
        let result = self.snapshot();
        ALLOCATIONS.with(|cell| cell.set(None));
        result
    }
}

impl Drop for Measurement {
    fn drop(&mut self) {
        ALLOCATIONS.with(|cell| cell.set(None));
    }
}

fn graph(source: &str) -> TransformIrV0 {
    lower_transform_ir_from_source(source, StyleDialect::Css, "holder-lifecycle")
}

fn value_id(ir: &TransformIrV0) -> IrNodeIdV0 {
    ir.nodes()
        .iter()
        .find(|node| node.kind == IrNodeKindV0::Value)
        .expect("fixture has a real value")
        .node_id
        .clone()
}

fn rewrite(ir: &mut TransformIrV0, id: &IrNodeIdV0, text: &str) {
    let region = IrEditRegionV0::full(ir.source_byte_len);
    let mut transaction = IrTransactionV0::new(ir, "holder-lifecycle", region);
    transaction.replace_node(id, text).expect("admitted edit");
    transaction.commit().expect("valid transaction");
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Holders {
    SameNode,
    DistinctNodes,
    SameTarget,
    DistinctStates,
    IndependentGraphs,
}

#[derive(Serialize)]
struct Batch {
    holders: Holders,
    count: usize,
    vector_bytes: usize,
    after_build: Allocations,
    clone_phase: Option<Allocations>,
    retained_after_graph_drop: Allocations,
    after_release: Allocations,
}

impl Batch {
    fn retained_witness_bytes(&self) -> i128 {
        self.retained_after_graph_drop.live_bytes() - self.vector_bytes as i128
    }
}

fn allocation_delta(after: Allocations, before: Allocations) -> Allocations {
    Allocations {
        allocated_bytes: after.allocated_bytes - before.allocated_bytes,
        released_bytes: after.released_bytes - before.released_bytes,
        allocation_calls: after.allocation_calls - before.allocation_calls,
        release_calls: after.release_calls - before.release_calls,
        reallocation_calls: after.reallocation_calls - before.reallocation_calls,
        overflowed: before.overflowed || after.overflowed,
    }
}

fn batch(source: &str, count: usize, holders: Holders) -> Batch {
    let measurement = Measurement::start();
    let mut ir = graph(source);
    assert!(ir.nodes().len() >= count);
    let after_build = measurement.snapshot();
    let vector_bytes;
    let clone_phase;
    let retained_after_graph_drop;
    match holders {
        Holders::SameNode | Holders::DistinctNodes | Holders::IndependentGraphs => {
            let mut held = Vec::<IrNodeIdV0>::with_capacity(count);
            vector_bytes = held.capacity() * std::mem::size_of::<IrNodeIdV0>();
            let before = measurement.snapshot();
            for index in 0..count {
                let id = match holders {
                    Holders::SameNode => ir.nodes()[0].node_id.clone(),
                    Holders::DistinctNodes => ir.nodes()[index].node_id.clone(),
                    Holders::IndependentGraphs => {
                        let other = ir.clone();
                        let id = other.nodes()[0].node_id.clone();
                        assert!(ir.node(&id).is_err(), "clone has its own owner");
                        id
                    }
                    _ => unreachable!(),
                };
                held.push(id);
            }
            clone_phase = Some(allocation_delta(measurement.snapshot(), before));
            drop(ir);
            retained_after_graph_drop = measurement.snapshot();
            std::hint::black_box(&held);
            drop(held);
        }
        Holders::SameTarget | Holders::DistinctStates => {
            let id = value_id(&ir);
            let mut held = Vec::<IrTargetV0>::with_capacity(count);
            vector_bytes = held.capacity() * std::mem::size_of::<IrTargetV0>();
            let before = measurement.snapshot();
            for index in 0..count {
                held.push(ir.observe_node(&id).expect("real current target"));
                if matches!(holders, Holders::DistinctStates) {
                    rewrite(&mut ir, &id, if index % 2 == 0 { " blue" } else { " red" });
                    assert!(ir.resolve_target(held.last().unwrap()).is_err());
                }
            }
            clone_phase = Some(allocation_delta(measurement.snapshot(), before));
            drop(id);
            drop(ir);
            retained_after_graph_drop = measurement.snapshot();
            std::hint::black_box(&held);
            drop(held);
        }
    }
    let after_release = measurement.finish();
    Batch {
        holders,
        count,
        vector_bytes,
        after_build,
        clone_phase,
        retained_after_graph_drop,
        after_release,
    }
}

#[test]
fn ir_node_and_edit_state_allocations_follow_live_holders() {
    let source = (0..32)
        .map(|index| format!(".card{index} {{ color: red; }}\n"))
        .collect::<String>();
    // Warm every branch before the complete tracked phases. No warmup result
    // is counted as allocation evidence; each phase includes build through drop.
    for holders in [
        Holders::SameNode,
        Holders::DistinctNodes,
        Holders::SameTarget,
        Holders::DistinctStates,
        Holders::IndependentGraphs,
    ] {
        let _ = batch(&source, 2, holders);
    }
    let positive = Measurement::start();
    let mut bytes = Vec::with_capacity(1024);
    bytes.resize(1024, 7_u8);
    bytes.reserve(4096);
    std::hint::black_box(&mut bytes);
    drop(bytes);
    let positive = positive.finish();
    assert!(
        positive.allocated_bytes >= 6144 && positive.reallocation_calls > 0,
        "allocation and successful realloc positive control must be visible"
    );
    assert_eq!(positive.live_bytes(), 0);
    assert!(!positive.overflowed);

    let same32 = batch(&source, 32, Holders::SameNode);
    let same64 = batch(&source, 64, Holders::SameNode);
    let distinct32 = batch(&source, 32, Holders::DistinctNodes);
    let distinct64 = batch(&source, 64, Holders::DistinctNodes);
    let targets32 = batch(&source, 32, Holders::SameTarget);
    let targets64 = batch(&source, 64, Holders::SameTarget);
    let states32 = batch(&source, 32, Holders::DistinctStates);
    let states64 = batch(&source, 64, Holders::DistinctStates);
    let graphs32 = batch(&source, 32, Holders::IndependentGraphs);
    let graphs64 = batch(&source, 64, Holders::IndependentGraphs);
    let reports = [
        &same32,
        &same64,
        &distinct32,
        &distinct64,
        &targets32,
        &targets64,
        &states32,
        &states64,
        &graphs32,
        &graphs64,
    ];
    for report in reports {
        assert!(!report.after_release.overflowed);
        assert_eq!(
            report.after_release.live_bytes(),
            0,
            "all holders released must leave no retained graph witness allocations"
        );
        assert!(
            report.retained_witness_bytes() > 0,
            "a retained identity outlives the source graph allocation"
        );
    }
    for report in [
        &same32,
        &same64,
        &distinct32,
        &distinct64,
        &targets32,
        &targets64,
    ] {
        assert_eq!(
            report.clone_phase.unwrap().allocated_bytes,
            0,
            "cloning admitted live IDs/targets into reserved storage must not mint witnesses"
        );
    }
    assert_eq!(
        same32.retained_witness_bytes(),
        same64.retained_witness_bytes()
    );
    assert_eq!(
        targets32.retained_witness_bytes(),
        targets64.retained_witness_bytes()
    );
    let node_bytes32 = (distinct32.retained_witness_bytes() - same32.retained_witness_bytes()) / 31;
    let node_bytes64 = (distinct64.retained_witness_bytes() - same64.retained_witness_bytes()) / 63;
    assert!(node_bytes32 > 0);
    assert_eq!(node_bytes32, node_bytes64);
    assert_eq!(
        distinct32.retained_witness_bytes() - same32.retained_witness_bytes(),
        node_bytes32 * 31
    );
    assert_eq!(
        distinct64.retained_witness_bytes() - same64.retained_witness_bytes(),
        node_bytes64 * 63
    );
    let owner_bytes = same32.retained_witness_bytes() - node_bytes32;
    assert!(owner_bytes > 0);
    assert_eq!(
        graphs32.retained_witness_bytes(),
        (owner_bytes + node_bytes32) * 32
    );
    assert_eq!(
        graphs64.retained_witness_bytes(),
        (owner_bytes + node_bytes32) * 64
    );
    let state_bytes = targets32.retained_witness_bytes() - same32.retained_witness_bytes();
    assert!(state_bytes > 0);
    assert_eq!(
        states32.retained_witness_bytes() - targets32.retained_witness_bytes(),
        state_bytes * 31
    );
    assert_eq!(
        states64.retained_witness_bytes() - targets64.retained_witness_bytes(),
        state_bytes * 63
    );

    let measurement = Measurement::start();
    let mut ir = graph(".card { color: red; }");
    let id = value_id(&ir);
    let mut steady_commit_materialization = [0_i128; 5];
    for checkpoint in &mut steady_commit_materialization {
        for iteration in 0..128 {
            rewrite(
                &mut ir,
                &id,
                if iteration % 2 == 0 { " blue" } else { " red" },
            );
            drop(materialize_transform_ir_printed_source(&mut ir).expect("materialized edit"));
        }
        *checkpoint = measurement.snapshot().live_bytes();
    }
    let before_session = measurement.snapshot();
    let mut inside_session = Allocations::default();
    let rejected: Result<(), ()> = ir.with_edit_session(|session| {
        assert!(session.view().node(&id).is_ok());
        inside_session = measurement.snapshot();
        Err(())
    });
    assert!(rejected.is_err());
    let after_session = measurement.snapshot();
    assert!(
        ir.node(&id).is_ok(),
        "rollback preserves genuine original identity"
    );
    drop(id);
    drop(ir);
    let after_release = measurement.finish();
    assert_eq!(after_release.live_bytes(), 0);
    assert!(!after_release.overflowed);
    assert!(
        steady_commit_materialization
            .iter()
            .all(|live| *live == steady_commit_materialization[0]),
        "released edit states must not retain history across repeated materialized snapshots"
    );

    let measurement = Measurement::start();
    let original = graph(".original { color: red; }");
    let target = original.observe_node(&original.root_nodes()[0]).unwrap();
    drop(original);
    let held_before_churn = measurement.snapshot();
    let mut changing_graph_checkpoints = [0_i128; 4];
    for (generation, checkpoint) in changing_graph_checkpoints.iter_mut().enumerate() {
        for index in 0..128 {
            let source = format!(".changing{generation}_{index} {{ color: blue; }}");
            let changing = graph(&source);
            let target = changing.observe_node(&changing.root_nodes()[0]).unwrap();
            drop(changing);
            drop(target);
        }
        *checkpoint = measurement.snapshot().live_bytes();
    }
    drop(target);
    let changing_after_release = measurement.finish();
    assert!(
        changing_graph_checkpoints
            .iter()
            .all(|live| *live == held_before_churn.live_bytes()),
        "changing graph history must not retain released node/state/owner witnesses"
    );
    assert_eq!(changing_after_release.live_bytes(), 0);
    assert!(!changing_after_release.overflowed);

    println!(
        "ir-holder-allocation {}",
        serde_json::json!({
            "domain": "requested Rust allocation sizes on this test thread",
            "exclusions": ["other threads", "RSS", "allocator usable size", "timing", "historical baseline speed"],
            "positiveControl": positive,
            "batches": reports,
            "derivedRequestedBytes": {"perNodeWitness": node_bytes32, "perOwner": owner_bytes, "perEditState": state_bytes},
            "steadyCommitMaterialization": steady_commit_materialization,
            "sessionBefore": before_session, "sessionInside": inside_session, "sessionAfter": after_session,
            "afterRelease": after_release,
            "heldBeforeChangingGraphs": held_before_churn,
            "changingGraphCheckpoints": changing_graph_checkpoints,
            "changingAfterRelease": changing_after_release,
        })
    );
}
