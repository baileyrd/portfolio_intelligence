//! `knowledge-import`: import one authorized export into the local knowledge store (D96).
use portfolio_adapters::{knowledge, knowledge_store::KnowledgeSqliteStore};
use portfolio_app::knowledge_import::{import, tombstone};
use portfolio_domain::knowledge::{Coverage, ImportBatch, ImportLimits, Retention};
use portfolio_domain::source::{SourceKind, SourceScope};
use portfolio_domain::Result;
use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;

/// `DATABASE SCOPE_ID FORMAT INPUT [--source-id ID] [--coverage unknown|complete] [--tombstone ID]... [--retain-original]`
pub fn run(args: &[String]) -> Result<Value> {
    let [database, scope_id, format, input, flags @ ..] = args else {
        return Err("knowledge-import needs DATABASE SCOPE_ID FORMAT INPUT".into());
    };
    let (mut source_id, mut coverage, mut tombstones) = (None, Coverage::Unknown, Vec::new());
    let mut retention = Retention::DigestOnly;
    let mut flags = flags.iter().peekable();
    while let Some(flag) = flags.next() {
        if flag == "--retain-original" {
            retention = Retention::KeepOriginal;
            continue;
        }
        let value = flags.next().ok_or("a flag needs a value")?;
        match flag.as_str() {
            "--source-id" => source_id = Some(value.clone()),
            "--coverage" => {
                coverage = match value.as_str() {
                    "unknown" => Coverage::Unknown,
                    "complete" => Coverage::Complete,
                    _ => return Err("--coverage is unknown or complete".into()),
                }
            }
            "--tombstone" => tombstones.push(value.clone()),
            other => return Err(format!("unknown flag {other}").into()),
        }
    }
    let scope = SourceScope {
        source: SourceKind::ConversationExport,
        id: scope_id.clone(),
    };
    let limits = ImportLimits::default();
    // Bounded read: a FIFO, /dev/zero or a growing file can never exceed the import limit in memory.
    let mut bytes = Vec::new();
    std::fs::File::open(input)?
        .take(limits.max_bytes as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limits.max_bytes {
        return Err("input is larger than the import byte limit".into());
    }
    let (batch, skipped_empty): (ImportBatch, Vec<String>) = match format.as_str() {
        "markdown" => {
            let id = source_id
                .or_else(|| {
                    Path::new(input)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .ok_or("--source-id is required")?;
            (
                knowledge::parse_markdown(&scope, &id, &bytes, coverage, limits)
                    .map_err(|e| format!("cannot import: {e:?}"))?,
                Vec::new(),
            )
        }
        "chatgpt" => {
            let p = knowledge::parse_chatgpt_conversations(&scope, &bytes, coverage, limits)
                .map_err(|e| format!("cannot import: {e:?}"))?;
            (p.batch, p.skipped_empty)
        }
        _ => return Err("FORMAT is markdown or chatgpt".into()),
    };
    let mut store = KnowledgeSqliteStore::open(Path::new(database))
        .map_err(|e| format!("cannot open knowledge store: {e:?}"))?;
    // Nothing cancels a command-line import; cancellation stays a library property (D96).
    let report = import(&mut store, &scope, &batch, retention, None, || false)
        .map_err(|e| format!("cannot import: {e:?}"))?;
    let mut tombstoned = report.tombstoned;
    for id in &tombstones {
        if tombstone(&mut store, &scope, id).map_err(|e| format!("cannot tombstone: {e:?}"))? {
            tombstoned.push(id.clone());
        }
    }
    let outcomes: Vec<Value> = report
        .outcomes
        .iter()
        .map(|(id, o)| json!({"source_id": id, "outcome": format!("{o:?}").to_lowercase()}))
        .collect();
    Ok(json!({
        "schema_version": 1,
        "scope": scope_id,
        "artifact_sha256": batch.artifact_sha256,
        "coverage": coverage,
        "retention": retention,
        "outcomes": outcomes,
        "tombstoned": tombstoned,
        "skipped_empty": skipped_empty,
    }))
}
