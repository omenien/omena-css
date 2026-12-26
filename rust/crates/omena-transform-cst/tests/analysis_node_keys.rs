#![expect(
    clippy::unwrap_used,
    reason = "a failed measurement or missing fixture witness must abort the test"
)]

use omena_parser::{StyleDialect, facts_from_cst};
use omena_transform_cst::{
    LexedNodeKeyCatalogV0, ParsedNodeKeyCatalogV0, SCSS_CONTROL_FLOW_DEPTH_WITNESS_NODE_COUNT_V0,
    StableNodeKeyU64V0, build_stable_transform_ir_from_source,
    scss_control_flow_depth_witness_node_keys_v0,
};
use std::collections::BTreeSet;

#[test]
fn analysis_catalog_nested_native_function_owns_each_name_token_once() {
    let source =
        ".a { color: if(style(--x: y): if(media(width > 1px): red; else: blue); else: green); }";
    let parsed = ParsedNodeKeyCatalogV0::parse(source, StyleDialect::Css);
    let lexed = LexedNodeKeyCatalogV0::lex(source, StyleDialect::Css);
    let expected = [
        "css-value-control:branchIf@12..83",
        "css-value-control:branchIf@30..69",
    ];
    for sites in [parsed.control_flow_sites(), lexed.control_flow_sites()] {
        assert_eq!(
            sites
                .iter()
                .map(|site| site.node_key().unwrap().provenance_text())
                .collect::<Vec<_>>(),
            expected,
            "one issued key per physical native function name"
        );
        assert_eq!(
            sites
                .iter()
                .map(|site| site.node_key().unwrap())
                .collect::<BTreeSet<_>>()
                .len(),
            2
        );
        assert!(sites.iter().all(|site| site.source() == source));
    }
}

#[test]
fn analysis_catalog_uppercase_and_distinct_native_occurrences_keep_wire_order() {
    let source = ".a { color: if(style(--theme: dark): black; else: white); width: IF(supports(width: 1px): 1px; else: 2px); }";
    let parsed = ParsedNodeKeyCatalogV0::parse(source, StyleDialect::Css);
    let scanner = LexedNodeKeyCatalogV0::lex(source, StyleDialect::Css);
    let sites = parsed.control_flow_sites();
    assert_eq!(sites.len(), 2);
    assert_ne!(sites[0].node_key().unwrap(), sites[1].node_key().unwrap());
    assert_eq!(
        source.get(sites[0].source_span().start..sites[0].source_span().start + 2),
        Some("if")
    );
    assert_eq!(
        source.get(sites[1].source_span().start..sites[1].source_span().start + 2),
        Some("IF")
    );
    assert_eq!(
        sites
            .iter()
            .map(|site| site.node_key().unwrap())
            .collect::<Vec<_>>(),
        scanner
            .control_flow_sites()
            .iter()
            .map(|site| site.node_key().unwrap())
            .collect::<Vec<_>>()
    );
    let keys = sites
        .iter()
        .map(|site| site.node_key().unwrap().clone())
        .collect::<Vec<_>>();
    let mut typed = keys.clone();
    typed.sort();
    let mut wire = keys
        .iter()
        .map(StableNodeKeyU64V0::provenance_text)
        .collect::<Vec<_>>();
    wire.sort();
    assert_eq!(
        typed
            .iter()
            .map(StableNodeKeyU64V0::provenance_text)
            .collect::<Vec<_>>(),
        wire
    );
}

#[test]
fn analysis_catalog_symbol_and_return_sites_bind_authentic_source_facts() {
    let source = "@mixin paint($x: red) { color: $x; } @function scale($x) { @return $x * 2; } .a { @include paint(blue); width: scale(2px); }";
    let catalog = ParsedNodeKeyCatalogV0::parse(source, StyleDialect::Scss);
    let symbols = catalog.sass_symbol_sites();
    assert_eq!(
        symbols
            .iter()
            .map(|site| site.kind())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([
            "mixinDeclaration",
            "mixinInclude",
            "functionDeclaration",
            "functionCall"
        ])
    );
    let facts = facts_from_cst(source, catalog.parsed());
    for site in &symbols {
        assert!(facts.sass_symbols.contains(site.symbol()));
        assert_eq!(site.source(), source);
        assert_eq!(
            site.syntax().text_range(),
            catalog.parsed().syntax().text_range()
        );
        assert!(
            site.node_key()
                .unwrap()
                .provenance_text()
                .starts_with("scss-call-return:")
        );
    }
    let returns = catalog.return_sites();
    assert_eq!(returns.len(), 1);
    assert_eq!(source.get(returns[0].source_span()), Some("@return"));
    let scanner = LexedNodeKeyCatalogV0::lex(source, StyleDialect::Scss);
    let scanned = scanner.return_sites();
    assert_eq!(scanned.len(), 1);
    assert_eq!(
        returns[0].node_key().unwrap(),
        scanned[0].node_key().unwrap()
    );
    assert_eq!(
        scanned[0].lexed().tokens()[scanned[0].token_index()].text,
        "@return"
    );
}

#[test]
fn analysis_catalog_absence_recovery_and_sass_boundaries_stay_source_owned() {
    for dialect in [
        StyleDialect::Css,
        StyleDialect::Scss,
        StyleDialect::Sass,
        StyleDialect::Less,
    ] {
        let parsed = ParsedNodeKeyCatalogV0::parse("", dialect);
        let lexed = LexedNodeKeyCatalogV0::lex("", dialect);
        assert!(parsed.control_flow_sites().is_empty());
        assert!(parsed.return_sites().is_empty());
        assert!(parsed.sass_symbol_sites().is_empty());
        assert!(lexed.control_flow_sites().is_empty());
        assert!(lexed.return_sites().is_empty());
    }
    let unsupported = "@if true { @return red; }";
    let parsed = ParsedNodeKeyCatalogV0::parse(unsupported, StyleDialect::Less);
    let lexed = LexedNodeKeyCatalogV0::lex(unsupported, StyleDialect::Less);
    assert!(
        parsed.control_flow_sites().is_empty()
            && parsed.return_sites().is_empty()
            && parsed.sass_symbol_sites().is_empty()
    );
    assert!(lexed.control_flow_sites().is_empty() && lexed.return_sites().is_empty());
    // Recovery is observed through its actual parsed source, without substituting token streams.
    for (source, dialect) in [
        ("@if true; @while false", StyleDialect::Scss),
        (
            "@if true { @function broken($x) { @return $x;",
            StyleDialect::Scss,
        ),
        (".a { color: if(style(--x: y): red;", StyleDialect::Css),
        (
            "@if true\n  @return red\n@else\n  @return blue\n",
            StyleDialect::Sass,
        ),
    ] {
        let catalog = ParsedNodeKeyCatalogV0::parse(source, dialect);
        let scanner = LexedNodeKeyCatalogV0::lex(source, dialect);
        for sites in [catalog.control_flow_sites(), scanner.control_flow_sites()] {
            for site in sites {
                assert_eq!(site.source(), source);
                assert!(source.get(site.source_span()).is_some());
            }
        }
        for site in catalog.return_sites() {
            assert_eq!(source.get(site.source_span()), Some("@return"));
        }
    }
}

#[test]
fn analysis_catalog_key_scope_is_per_source_and_seed_wire_is_preserved() {
    let red = "@if true { .a { color: red; } }";
    let tan = "@if true { .a { color: tan; } }";
    let catalogs =
        [red, tan, red].map(|source| ParsedNodeKeyCatalogV0::parse(source, StyleDialect::Scss));
    let keys = catalogs
        .iter()
        .map(|catalog| {
            let sites = catalog.control_flow_sites();
            assert_eq!(sites.len(), 1);
            sites[0].node_key().unwrap().clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        keys[0], keys[1],
        "role/span keys intentionally do not encode source content or modules"
    );
    assert_eq!(keys[0], keys[2]);
    assert_eq!(
        serde_json::to_value(&keys[0]).unwrap(),
        serde_json::json!(keys[0].as_u64().to_string())
    );
    let ir = build_stable_transform_ir_from_source(
        ".button { color: red; }",
        StyleDialect::Css,
        "key-wire-control",
    );
    let selector = ir
        .nodes()
        .iter()
        .find(|node| node.semantic_key() == "class-selector:button")
        .unwrap();
    assert_eq!(
        selector
            .additive_node_key_u64()
            .unwrap()
            .unwrap()
            .provenance_text(),
        "class-selector:button"
    );
}

#[test]
fn analysis_catalog_fixed_synthetic_factory_issues_all_forty_keys() {
    let keys = scss_control_flow_depth_witness_node_keys_v0().unwrap();
    assert_eq!(keys.len(), 40);
    assert_eq!(keys.len(), SCSS_CONTROL_FLOW_DEPTH_WITNESS_NODE_COUNT_V0);
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), 40);
    assert_eq!(
        keys[0].provenance_text(),
        "scss-control-propagation-depth-witness:loop@0..1"
    );
    assert_eq!(
        keys[39].provenance_text(),
        "scss-control-propagation-depth-witness:loop@39..40"
    );
    assert_eq!(
        keys,
        scss_control_flow_depth_witness_node_keys_v0().unwrap()
    );
}
