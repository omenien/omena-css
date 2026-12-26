use std::{hint::black_box, mem::ManuallyDrop};

use iai_callgrind::{
    Callgrind, EntryPoint, LibraryBenchmarkConfig, client_requests::callgrind, library_benchmark,
    library_benchmark_group, main,
};
use omena_abstract_value::top_class_value;
use omena_benchmarks::style_corpus;
use omena_cascade::{
    CSS_PROPERTY_METADATA_RECORDS_V1, CssPropertyMetadataRecordStaticV1,
    css_property_metadata_for_property_in_records,
};
use omena_cross_file_summary::{UnifiedHypergraphEdgeKindV0, UnifiedHypergraphHyperedgeV0};
use omena_parser::StyleDialect;
use omena_query::{
    OmenaQueryStyleMemoHostV0, OmenaQueryStyleResolutionInputsV0, OmenaQueryStyleSourceInputV0,
};
use omena_streaming_ifds::{
    DemandSlicedMonotoneFactPropagationDemandIndexV0,
    DemandSlicedMonotoneFactPropagationEventInputV0,
    demand_sliced_monotone_fact_propagation_demand_index_v0,
    demand_sliced_monotone_fact_propagation_event_input_v0,
    run_demand_sliced_monotone_fact_propagation_demand_with_index_v0,
};
use omena_syntax::ident::{CanonicalStandardPropertyNameV0, PropertyNameV0};
use omena_transform_cst::{
    IrEditRegionV0, IrNodeIdV0, IrNodeKindV0, IrTransactionV0, TransformIrV0,
    lower_transform_ir_from_source, reset_transform_ir_metadata_telemetry,
    transform_ir_metadata_telemetry_snapshot,
};

#[library_benchmark(setup = setup_property_metadata_lookup_registry_n)]
fn property_metadata_lookup_registry_n(fixture: PropertyMetadataLookupFixture) -> usize {
    measure_property_metadata_lookup(fixture)
}

#[library_benchmark(setup = setup_property_metadata_lookup_registry_full)]
fn property_metadata_lookup_registry_full(fixture: PropertyMetadataLookupFixture) -> usize {
    measure_property_metadata_lookup(fixture)
}

#[library_benchmark]
fn cold_open_query_corpus_n() -> usize {
    measure_cold_open_query_corpus(1)
}

#[library_benchmark]
fn cold_open_query_corpus_2n() -> usize {
    measure_cold_open_query_corpus(2)
}

#[library_benchmark(
    config = query_only_callgrind_config(),
    setup = setup_memoized_recheck_query_corpus_n
)]
fn memoized_recheck_query_corpus_n(fixture: RecheckFixture) -> usize {
    measure_memoized_recheck_query_corpus(fixture)
}

#[library_benchmark(
    config = query_only_callgrind_config(),
    setup = setup_memoized_recheck_query_corpus_2n
)]
fn memoized_recheck_query_corpus_2n(fixture: RecheckFixture) -> usize {
    measure_memoized_recheck_query_corpus(fixture)
}

#[library_benchmark(
    config = query_only_callgrind_config(),
    setup = setup_committed_graph_edit_query_corpus_n
)]
fn committed_graph_edit_query_corpus_n(fixture: RecheckFixture) -> usize {
    measure_committed_graph_edit_query_corpus(fixture)
}

#[library_benchmark(
    config = query_only_callgrind_config(),
    setup = setup_committed_graph_edit_query_corpus_2n
)]
fn committed_graph_edit_query_corpus_2n(fixture: RecheckFixture) -> usize {
    measure_committed_graph_edit_query_corpus(fixture)
}

#[library_benchmark(setup = setup_transform_ir_mutation_density_m)]
fn transform_ir_mutation_density_m(fixture: TransformIrMutationFixture) -> usize {
    measure_transform_ir_mutation_density(fixture)
}

#[library_benchmark(setup = setup_transform_ir_mutation_density_2m)]
fn transform_ir_mutation_density_2m(fixture: TransformIrMutationFixture) -> usize {
    measure_transform_ir_mutation_density(fixture)
}

#[library_benchmark(setup = setup_transform_ir_mutation_density_4m)]
fn transform_ir_mutation_density_4m(fixture: TransformIrMutationFixture) -> usize {
    measure_transform_ir_mutation_density(fixture)
}

#[library_benchmark(setup = setup_transform_ir_lowering_n)]
fn transform_ir_lowering_n(source: String) -> usize {
    measure_transform_ir_lowering(source)
}

#[library_benchmark(setup = setup_transform_ir_lowering_2n)]
fn transform_ir_lowering_2n(source: String) -> usize {
    measure_transform_ir_lowering(source)
}

#[library_benchmark(setup = setup_transform_ir_lowering_4n)]
fn transform_ir_lowering_4n(source: String) -> usize {
    measure_transform_ir_lowering(source)
}

#[library_benchmark(
    config = query_only_callgrind_config(),
    setup = setup_demand_monotone_fact_propagation_fixed_query_corpus_n
)]
fn demand_monotone_fact_propagation_fixed_query_corpus_n(
    fixture: ManuallyDrop<DemandFixture>,
) -> usize {
    measure_demand_monotone_fact_propagation_fixed_query_corpus(&fixture)
}

#[library_benchmark(
    config = query_only_callgrind_config(),
    setup = setup_demand_monotone_fact_propagation_fixed_query_corpus_2n
)]
fn demand_monotone_fact_propagation_fixed_query_corpus_2n(
    fixture: ManuallyDrop<DemandFixture>,
) -> usize {
    measure_demand_monotone_fact_propagation_fixed_query_corpus(&fixture)
}

#[library_benchmark(
    config = query_only_callgrind_config(),
    setup = setup_demand_monotone_fact_propagation_fixed_query_corpus_4n
)]
fn demand_monotone_fact_propagation_fixed_query_corpus_4n(
    fixture: ManuallyDrop<DemandFixture>,
) -> usize {
    measure_demand_monotone_fact_propagation_fixed_query_corpus(&fixture)
}

#[library_benchmark(
    config = query_only_callgrind_config(),
    setup = setup_demand_monotone_fact_propagation_fixed_query_corpus_8n
)]
fn demand_monotone_fact_propagation_fixed_query_corpus_8n(
    fixture: ManuallyDrop<DemandFixture>,
) -> usize {
    measure_demand_monotone_fact_propagation_fixed_query_corpus(&fixture)
}

fn query_only_callgrind_config() -> LibraryBenchmarkConfig {
    let mut config = LibraryBenchmarkConfig::default();
    config.tool(Callgrind::with_args(["--instr-atstart=no"]).entry_point(EntryPoint::None));
    config
}

fn measure_cold_open_query_corpus(repetitions: usize) -> usize {
    let corpus = query_corpus(repetitions);
    let target_path = corpus[0].style_path.as_str();
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let mut host = OmenaQueryStyleMemoHostV0::new();
    let diagnostics = host.workspace_style_diagnostics(
        target_path,
        corpus.as_slice(),
        &[],
        &[],
        &[],
        &resolution_inputs,
    );
    black_box(diagnostics);
    corpus.iter().map(|source| source.style_source.len()).sum()
}

struct DemandFixture {
    start_node_ids: Vec<String>,
    target_node_ids: Vec<String>,
    index: DemandSlicedMonotoneFactPropagationDemandIndexV0,
    events: Vec<DemandSlicedMonotoneFactPropagationEventInputV0>,
    source_hyperedges: Vec<UnifiedHypergraphHyperedgeV0>,
    corpus_edge_count: usize,
}

struct RecheckFixture {
    corpus: Vec<OmenaQueryStyleSourceInputV0>,
    host: OmenaQueryStyleMemoHostV0,
    resolution_inputs: OmenaQueryStyleResolutionInputsV0,
    target_path: String,
}

struct TransformIrMutationFixture {
    ir: TransformIrV0,
    value_ids: Vec<IrNodeIdV0>,
}

type PropertyMetadataLookup = fn(
    &CanonicalStandardPropertyNameV0,
    &'static [CssPropertyMetadataRecordStaticV1],
) -> Option<&'static CssPropertyMetadataRecordStaticV1>;

struct PropertyMetadataLookupFixture {
    records: &'static [CssPropertyMetadataRecordStaticV1],
    lookup: PropertyMetadataLookup,
    property: CanonicalStandardPropertyNameV0,
}

fn setup_property_metadata_lookup_registry_n() -> PropertyMetadataLookupFixture {
    setup_property_metadata_lookup_registry(64)
}

fn setup_property_metadata_lookup_registry_full() -> PropertyMetadataLookupFixture {
    setup_property_metadata_lookup_registry(CSS_PROPERTY_METADATA_RECORDS_V1.len())
}

fn setup_property_metadata_lookup_registry(row_count: usize) -> PropertyMetadataLookupFixture {
    let lookup = match std::env::var("OMENA_PROPERTY_METADATA_LOOKUP_PROBE").as_deref() {
        Ok("linear") => linear_property_metadata_lookup as PropertyMetadataLookup,
        _ => css_property_metadata_for_property_in_records as PropertyMetadataLookup,
    };
    PropertyMetadataLookupFixture {
        records: &CSS_PROPERTY_METADATA_RECORDS_V1[..row_count],
        lookup,
        property: PropertyNameV0::canonical_standard_key("zzzz-unregistered-property"),
    }
}

fn measure_property_metadata_lookup(fixture: PropertyMetadataLookupFixture) -> usize {
    let mut misses = 0usize;
    for _ in 0..4_096 {
        misses += (fixture.lookup)(&fixture.property, fixture.records).is_none() as usize;
    }
    black_box(misses)
}

fn linear_property_metadata_lookup(
    property: &CanonicalStandardPropertyNameV0,
    records: &'static [CssPropertyMetadataRecordStaticV1],
) -> Option<&'static CssPropertyMetadataRecordStaticV1> {
    records
        .iter()
        .find(|record| record.canonical_name == property.as_str())
}

fn setup_memoized_recheck_query_corpus_n() -> RecheckFixture {
    setup_memoized_recheck_query_corpus(1)
}

fn setup_memoized_recheck_query_corpus_2n() -> RecheckFixture {
    setup_memoized_recheck_query_corpus(2)
}

fn setup_committed_graph_edit_query_corpus_n() -> RecheckFixture {
    setup_memoized_recheck_query_corpus(1)
}

fn setup_committed_graph_edit_query_corpus_2n() -> RecheckFixture {
    setup_memoized_recheck_query_corpus(2)
}

fn setup_transform_ir_mutation_density_m() -> TransformIrMutationFixture {
    setup_transform_ir_mutation_density(8)
}

fn setup_transform_ir_mutation_density_2m() -> TransformIrMutationFixture {
    setup_transform_ir_mutation_density(16)
}

fn setup_transform_ir_mutation_density_4m() -> TransformIrMutationFixture {
    setup_transform_ir_mutation_density(32)
}

fn setup_transform_ir_mutation_density(mutation_count: usize) -> TransformIrMutationFixture {
    let source = transform_ir_corpus(512);
    let ir = lower_transform_ir_from_source(
        source.as_str(),
        StyleDialect::Css,
        "z5-transform-ir-mutation-density.css",
    );
    let value_ids = ir
        .nodes()
        .iter()
        .filter(|node| node.kind == IrNodeKindV0::Value)
        .take(mutation_count)
        .map(|node| node.node_id.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        value_ids.len(),
        mutation_count,
        "fixed-N transform corpus must supply every requested mutation"
    );
    TransformIrMutationFixture { ir, value_ids }
}

fn setup_transform_ir_lowering_n() -> String {
    transform_ir_corpus(128)
}

fn setup_transform_ir_lowering_2n() -> String {
    transform_ir_corpus(256)
}

fn setup_transform_ir_lowering_4n() -> String {
    transform_ir_corpus(512)
}

fn setup_demand_monotone_fact_propagation_fixed_query_corpus_n() -> ManuallyDrop<DemandFixture> {
    ManuallyDrop::new(setup_demand_monotone_fact_propagation_fixed_query_corpus(1))
}

fn setup_demand_monotone_fact_propagation_fixed_query_corpus_2n() -> ManuallyDrop<DemandFixture> {
    ManuallyDrop::new(setup_demand_monotone_fact_propagation_fixed_query_corpus(2))
}

fn setup_demand_monotone_fact_propagation_fixed_query_corpus_4n() -> ManuallyDrop<DemandFixture> {
    ManuallyDrop::new(setup_demand_monotone_fact_propagation_fixed_query_corpus(4))
}

fn setup_demand_monotone_fact_propagation_fixed_query_corpus_8n() -> ManuallyDrop<DemandFixture> {
    ManuallyDrop::new(setup_demand_monotone_fact_propagation_fixed_query_corpus(8))
}

fn setup_memoized_recheck_query_corpus(repetitions: usize) -> RecheckFixture {
    let corpus = query_corpus(repetitions);
    let target_path = corpus[0].style_path.clone();
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let mut host = OmenaQueryStyleMemoHostV0::new();
    let initial = host.workspace_style_diagnostics(
        target_path.as_str(),
        corpus.as_slice(),
        &[],
        &[],
        &[],
        &resolution_inputs,
    );
    black_box(initial);

    RecheckFixture {
        corpus,
        host,
        resolution_inputs,
        target_path,
    }
}

fn setup_demand_monotone_fact_propagation_fixed_query_corpus(scale: usize) -> DemandFixture {
    let branch_count = 128 * scale;
    let chain_depth = 8;
    let mut hyperedges = Vec::<UnifiedHypergraphHyperedgeV0>::new();
    for branch in 0..branch_count {
        let mut tail = "root".to_string();
        for depth in 0..chain_depth {
            let head = format!("branch-{branch}-node-{depth}");
            hyperedges.push(demand_hyperedge(
                format!("edge-{branch}-{depth}"),
                tail.as_str(),
                head.as_str(),
            ));
            tail = head;
        }
    }
    let target_node_ids = vec![format!("branch-0-node-{}", chain_depth - 1)];
    let corpus_edge_count = hyperedges.len();
    let index = demand_sliced_monotone_fact_propagation_demand_index_v0(hyperedges.as_slice());
    DemandFixture {
        start_node_ids: vec!["root".to_string()],
        target_node_ids,
        index,
        events: vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-root",
            1,
            "root",
            top_class_value(),
            None,
        )],
        source_hyperedges: hyperedges,
        corpus_edge_count,
    }
}

/// Measure only the hot product query while the setup-owned cache remains alive.
/// Fixture teardown runs after the explicit Callgrind window has closed.
fn measure_memoized_recheck_query_corpus(mut fixture: RecheckFixture) -> usize {
    let RecheckFixture {
        corpus,
        host,
        resolution_inputs,
        target_path,
    } = &mut fixture;
    corpus[0]
        .style_source
        .push_str("\n.perfGateProbe { color: currentColor; }\n");
    callgrind::start_instrumentation();
    let diagnostics = host.workspace_style_diagnostics(
        target_path.as_str(),
        corpus.as_slice(),
        &[],
        &[],
        &[],
        resolution_inputs,
    );
    callgrind::stop_instrumentation();
    black_box(diagnostics);
    corpus.iter().map(|source| source.style_source.len()).sum()
}

fn measure_demand_monotone_fact_propagation_fixed_query_corpus(fixture: &DemandFixture) -> usize {
    black_box(fixture.source_hyperedges.len());
    callgrind::start_instrumentation();
    let report = run_demand_sliced_monotone_fact_propagation_demand_with_index_v0(
        fixture.start_node_ids.as_slice(),
        fixture.target_node_ids.as_slice(),
        &fixture.index,
        fixture.events.as_slice(),
    );
    callgrind::stop_instrumentation();
    let request_work = report
        .transfer_visit_count
        .saturating_add(report.fact_keys.len())
        .saturating_add(report.slice_scc_count);
    black_box(report);
    black_box(fixture.corpus_edge_count);
    request_work
}

fn measure_committed_graph_edit_query_corpus(mut fixture: RecheckFixture) -> usize {
    let RecheckFixture {
        corpus,
        host,
        resolution_inputs,
        target_path: _,
    } = &mut fixture;
    corpus[0]
        .style_source
        .push_str("\n.committedGraphProbe { color: currentColor; }\n");
    callgrind::start_instrumentation();
    let selector =
        host.workspace_revision_selector(corpus.as_slice(), &[], &[], &[], resolution_inputs);
    callgrind::stop_instrumentation();
    black_box(selector);
    corpus.iter().map(|source| source.style_source.len()).sum()
}

fn measure_transform_ir_mutation_density(mut fixture: TransformIrMutationFixture) -> usize {
    reset_transform_ir_metadata_telemetry();
    let source_byte_len = fixture.ir.source_byte_len;
    let mut transaction = IrTransactionV0::new(
        &mut fixture.ir,
        "z5-transform-ir-mutation-density",
        IrEditRegionV0::full(source_byte_len),
    );
    for (ordinal, node_id) in fixture.value_ids.iter().enumerate() {
        assert!(
            transaction
                .rewrite_value(node_id, format!("rgb({ordinal} 0 0)"))
                .is_ok(),
            "fixed-N transform mutation must succeed"
        );
    }
    assert!(
        transaction.commit().is_ok(),
        "fixed-N transform transaction must commit"
    );
    let telemetry = transform_ir_metadata_telemetry_snapshot();
    assert!(telemetry.refresh_conservation_holds());
    assert_eq!(
        telemetry.ir_mutation_count as usize,
        fixture.value_ids.len()
    );
    black_box(telemetry);
    fixture.ir.nodes().len()
}

fn measure_transform_ir_lowering(source: String) -> usize {
    let ir = lower_transform_ir_from_source(
        source.as_str(),
        StyleDialect::Css,
        "z5-transform-ir-lowering.css",
    );
    black_box(ir.indexes().by_parent.len())
}

fn transform_ir_corpus(rule_count: usize) -> String {
    let mut source = String::with_capacity(rule_count * 48);
    for index in 0..rule_count {
        source.push_str(
            format!(".perf-{index} {{ color: rgb({index} 0 0); margin: 0; }}\n").as_str(),
        );
    }
    source
}

fn demand_hyperedge(id: String, from: &str, to: &str) -> UnifiedHypergraphHyperedgeV0 {
    let edge_kind = UnifiedHypergraphEdgeKindV0::ComposesLocal;
    let source_edge_kind = edge_kind.as_wire_label();
    UnifiedHypergraphHyperedgeV0 {
        schema_version: "0",
        product: "omena-benchmarks.demand-monotone-fact-propagation-fixed-query",
        layer_marker: "hypergraph-monotone-fact-propagation",
        feature_gate: "hypergraph-monotone-fact-propagation",
        hyperedge_id: id.clone(),
        edge_kind,
        source_summary_edge_id: id,
        source_edge_kind,
        source_status: "known",
        tail_node_ids: vec![from.to_string()],
        head_node_id: to.to_string(),
        order_significant_tail: false,
    }
}

fn query_corpus(repetitions: usize) -> Vec<OmenaQueryStyleSourceInputV0> {
    let samples = style_corpus();
    let mut corpus = Vec::with_capacity(samples.len() * repetitions);
    for repetition in 0..repetitions {
        for sample in &samples {
            corpus.push(OmenaQueryStyleSourceInputV0 {
                style_path: format!("/workspace/perf/{repetition}/{}", sample.path),
                style_source: sample.source.clone(),
            });
        }
    }
    corpus
}

library_benchmark_group!(
    name = z5_perf_gate_spine;
    benchmarks =
        cold_open_query_corpus_n,
        cold_open_query_corpus_2n,
        memoized_recheck_query_corpus_n,
        memoized_recheck_query_corpus_2n,
        committed_graph_edit_query_corpus_n,
        committed_graph_edit_query_corpus_2n,
        property_metadata_lookup_registry_n,
        property_metadata_lookup_registry_full,
        transform_ir_mutation_density_m,
        transform_ir_mutation_density_2m,
        transform_ir_mutation_density_4m,
        transform_ir_lowering_n,
        transform_ir_lowering_2n,
        transform_ir_lowering_4n,
        demand_monotone_fact_propagation_fixed_query_corpus_n,
        demand_monotone_fact_propagation_fixed_query_corpus_2n,
        demand_monotone_fact_propagation_fixed_query_corpus_4n,
        demand_monotone_fact_propagation_fixed_query_corpus_8n
);

main!(
    config = LibraryBenchmarkConfig::default()
        .pass_through_env("OMENA_PROPERTY_METADATA_LOOKUP_PROBE");
    library_benchmark_groups = z5_perf_gate_spine
);
