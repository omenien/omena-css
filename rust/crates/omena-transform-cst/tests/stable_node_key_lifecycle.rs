#![expect(
    clippy::expect_used,
    reason = "a failed measurement or missing fixture witness must abort the test"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use omena_transform_cst::{
    StableNodeKeyU64V0, StableTransformIrNodeKindV0, StableTransformIrNodeV0, StyleDialect,
    build_stable_transform_ir_from_source,
};
use serde::Serialize;

// Requested Rust allocation sizes on this test thread, not usable sizes, RSS,
// parser cache attribution, or other threads. The complete build/issue/drop
// phase is tracked; issuance deltas begin only after source nodes are built.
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

fn nodes(family: &str, count: usize) -> Vec<StableTransformIrNodeV0> {
    (0..count)
        .map(|index| {
            let name = format!("allocation-{family}-{index}");
            build_stable_transform_ir_from_source(
                &format!(".{name} {{ color: red; }}"),
                StyleDialect::Css,
                "semantic:allocation-lifecycle",
            )
            .into_nodes()
            .into_iter()
            .find(|node| {
                node.kind() == StableTransformIrNodeKindV0::ClassSelector && node.label() == name
            })
            .expect("parser class node")
        })
        .collect()
}

fn key(node: &StableTransformIrNodeV0) -> StableNodeKeyU64V0 {
    node.additive_node_key_u64()
        .expect("normal checked issuance")
        .expect("parser node identity")
}

#[derive(Serialize)]
struct Batch {
    unique_identities: usize,
    after_build: Allocations,
    after_issuance: Allocations,
    retained_keys_after_nodes_drop: Allocations,
    after_release: Allocations,
}

impl Batch {
    fn issuance_live_bytes(&self) -> i128 {
        self.after_issuance.live_bytes() - self.after_build.live_bytes()
    }
}

fn batch(family: &str, count: usize) -> Batch {
    let measurement = Measurement::start();
    let nodes = nodes(family, count);
    let mut keys = Vec::with_capacity(count);
    let after_build = measurement.snapshot();
    keys.extend(nodes.iter().map(key));
    let after_issuance = measurement.snapshot();
    drop(nodes);
    let retained_keys_after_nodes_drop = measurement.snapshot();
    drop(keys);
    let after_release = measurement.finish();
    Batch {
        unique_identities: count,
        after_build,
        after_issuance,
        retained_keys_after_nodes_drop,
        after_release,
    }
}

#[test]
fn stable_node_key_allocation_lifecycle_tracks_live_holders() {
    // Warm process/TLS setup before complete counted phases. No measurements
    // from this warmup are used as evidence of candidate allocation behavior.
    let warm = nodes("warm", 128);
    for node in &warm {
        drop(key(node));
    }
    drop(warm);

    let positive = Measurement::start();
    let mut bytes = Vec::with_capacity(1024);
    bytes.resize(1024, 7_u8);
    bytes.reserve(4096);
    std::hint::black_box(&mut bytes);
    drop(bytes);
    let positive = positive.finish();
    assert!(!positive.overflowed);
    assert!(
        positive.allocated_bytes >= 6144,
        "known allocation and successful realloc must be observed"
    );
    assert!(positive.reallocation_calls > 0);
    assert_eq!(positive.live_bytes(), 0);

    let small = batch("small", 64);
    let large = batch("large", 128);
    for report in [&small, &large] {
        assert!(!report.after_release.overflowed);
        assert!(
            report.issuance_live_bytes() > 0,
            "new live identities must allocate witnesses"
        );
        assert!(
            report.retained_keys_after_nodes_drop.live_bytes() > 0,
            "keys outlive source nodes"
        );
        assert_eq!(
            report.after_release.live_bytes(),
            0,
            "last holders must release witness and index allocations"
        );
    }
    // A broad linear-growth control, not an allocator-layout or timing claim.
    assert!(large.issuance_live_bytes() > small.issuance_live_bytes());
    assert!(large.issuance_live_bytes() <= small.issuance_live_bytes() * 3);

    let measurement = Measurement::start();
    let original_nodes = nodes("repeated", 64);
    let held = original_nodes.iter().map(key).collect::<Vec<_>>();
    let mut repeated_issuance_live_bytes = [0_i128; 16];
    for delta in &mut repeated_issuance_live_bytes {
        let repeated_nodes = nodes("repeated", 64);
        let before = measurement.snapshot();
        for node in &repeated_nodes {
            drop(key(node));
        }
        *delta = measurement.snapshot().live_bytes() - before.live_bytes();
        drop(repeated_nodes);
    }
    drop(original_nodes);
    let retained_before_churn = measurement.snapshot();
    let mut retained_churn_checkpoints = [0_i128; 4];
    for (batch_index, checkpoint) in retained_churn_checkpoints.iter_mut().enumerate() {
        for generation in 0..128 {
            let changing = nodes(&format!("changing-{batch_index}-{generation}"), 1);
            drop(key(&changing[0]));
            drop(changing);
        }
        *checkpoint = measurement.snapshot().live_bytes();
    }
    drop(held);
    let after_release = measurement.finish();
    assert!(!after_release.overflowed);
    assert!(
        repeated_issuance_live_bytes.iter().all(|delta| *delta == 0),
        "repeated snapshots must reuse live witnesses without retained issuance allocations"
    );
    // Internal issuer tests separately assert the exact live row count after
    // every release. This bound allows BTreeMap node-layout slack while still
    // detecting history-proportional retention in actual allocation bytes.
    assert!(
        retained_churn_checkpoints
            .iter()
            .all(|live| *live <= retained_before_churn.live_bytes() + small.issuance_live_bytes())
    );
    assert_eq!(
        after_release.live_bytes(),
        0,
        "changing snapshots must not retain dead issuer allocations"
    );

    println!(
        "stable-key-allocation {}",
        serde_json::json!({
            "domain": "requested Rust allocations on the current test thread",
            "exclusions": ["other threads", "RSS", "allocator usable size", "timing"],
            "positiveControl": positive,
            "small": small,
            "large": large,
            "repeatedIssuanceLiveBytes": repeated_issuance_live_bytes,
            "retainedBeforeChurn": retained_before_churn,
            "retainedChurnCheckpoints": retained_churn_checkpoints,
            "afterRelease": after_release,
        })
    );
}
