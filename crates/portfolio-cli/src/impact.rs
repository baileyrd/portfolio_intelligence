//! `impact-build` and `impact`: offline, token-free Layer 1 impact graph (#1719 slice 1, D138, D142).
use portfolio_app::depgraph::NodeId;
use portfolio_app::impact_graph::{build, query, Bundle, Direction, GraphDoc};
use portfolio_domain::Result;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Flags after the positional arguments: `--name value` pairs, each allowed once, from `allowed`.
fn flags<'a>(args: &'a [String], allowed: &[&str]) -> Result<BTreeMap<&'a str, &'a str>> {
    let mut out = BTreeMap::new();
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        if !allowed.contains(&flag.as_str()) {
            return Err(format!("unknown flag {flag}").into());
        }
        let value = rest.next().ok_or("a flag needs a value")?;
        if out.insert(flag.as_str(), value.as_str()).is_some() {
            return Err(format!("{flag} given twice").into());
        }
    }
    Ok(out)
}

/// `impact-build BUNDLE_JSON GRAPH_JSON [--now RFC3339]`: rebuild the graph file from the bundle.
/// Returns the report and the bytes to write; `now` is injected by the caller (excluded from the digest).
pub fn build_command(args: &[String], now: String) -> Result<(Value, Vec<u8>)> {
    let opts = flags(&args[2..], &["--now"])?;
    let bundle: Bundle = serde_json::from_slice(&std::fs::read(&args[0])?)?;
    let doc = build(&bundle, opts.get("--now").copied().unwrap_or(&now))?;
    let bytes = serde_json::to_vec_pretty(&doc)?;
    let incomplete: Vec<_> = doc
        .repositories
        .iter()
        .filter(|r| !r.complete)
        .map(|r| r.repository_id.as_str())
        .collect();
    let report = json!({
        "schema_version": 1,
        "contract": doc.contract,
        "output": args[1],
        "digest": doc.digest,
        "repositories": doc.repositories.len(),
        "packages": doc.nodes.len(),
        "edges": doc.edges.len(),
        "incomplete_repositories": incomplete,
    });
    Ok((report, bytes))
}

/// `impact GRAPH_JSON REPOSITORY_ID PACKAGE [--current CURRENT_JSON] [--direction dependents|dependencies]`.
/// Read-only and offline. Returns the answer and whether it is complete (exit 0) or partial (exit 2).
pub fn query_command(args: &[String]) -> Result<(Value, bool)> {
    let opts = flags(&args[3..], &["--current", "--direction"])?;
    let direction = match opts.get("--direction").copied().unwrap_or("dependents") {
        "dependents" => Direction::Dependents,
        "dependencies" => Direction::Dependencies,
        other => return Err(format!("unknown direction {other}").into()),
    };
    let current: BTreeMap<String, String> = match opts.get("--current") {
        Some(file) => serde_json::from_slice(&std::fs::read(Path::new(file))?)?,
        None => BTreeMap::new(),
    };
    let doc: GraphDoc = serde_json::from_slice(&std::fs::read(&args[0])?)?;
    let start = NodeId {
        repository_id: args[1].clone(),
        package: args[2].clone(),
    };
    let answer = query(&doc, &start, direction, &current)?;
    let complete = answer.complete;
    Ok((serde_json::to_value(answer)?, complete))
}
