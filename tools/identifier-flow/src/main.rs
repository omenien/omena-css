//! Feed the production scanner's exact input vector to the differential harness.
//! This entrypoint deliberately shares its evaluator with the full workspace.
#[path = "../../../rust/crates/omena-diff-test/src/identifier_flow.rs"]
pub mod identifier_flow;

use identifier_flow::{solve_identifier_flow_for_sources, solve_workspace_identifier_flow};
use std::io::{self, BufWriter, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let report = match std::env::args().nth(1).as_deref() {
        Some("--stdin") => {
            let rows: Vec<(String, String, String)> = serde_json::from_reader(io::stdin().lock())?;
            let sources = rows
                .iter()
                .map(|(c, f, s)| (c.as_str(), f.as_str(), s.as_str()))
                .collect::<Vec<_>>();
            solve_identifier_flow_for_sources(
                "production-census",
                &sources,
                None,
                identifier_flow::WORKSPACE_PINNED_COMPARATOR_TESTS,
            )
        }
        Some("--executor") => solve_workspace_identifier_flow(
            &root,
            Some((
                "omena-transform-passes",
                "execute_transform_passes_on_source_with_active_lex_cache",
            )),
        ),
        Some("--workspace") => solve_workspace_identifier_flow(&root, None),
        _ => return Err("expected --stdin, --executor or --workspace".into()),
    };
    let mut output = BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut output, &report)?;
    output.flush()?;
    if !report.converged {
        return Err("incomplete identifier flow".into());
    }
    Ok(())
}
