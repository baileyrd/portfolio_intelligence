//! Map a RemindMe `remind_me_search` JSON envelope to read-only memory pages (#1034, M4.2).
//!
//! Pure parsing: a transport is separate work. Requests built here never ask for sensitive or raw
//! content. Unknown statuses become `Unknown` (never active); sensitive memories are redacted.
use portfolio_app::memory_retrieval::MemoryPage;
use portfolio_domain::memory::{MemoryRecord, MemoryState, Writer};
use portfolio_domain::source::SourceReadError;
use serde::Deserialize;

#[derive(Deserialize)]
struct Envelope {
    /// Required: an error body or an unknown shape must fail, not read as an empty search.
    memories: Vec<Hit>,
    #[serde(default)]
    trimmed: u32,
    #[serde(default)]
    trimmed_ids: Vec<String>,
    #[serde(default)]
    returned: u32,
    #[serde(default)]
    total_candidates: u32,
}

#[derive(Deserialize)]
struct Hit {
    memory: Memory,
}

#[derive(Deserialize)]
struct Memory {
    id: String,
    content: Option<String>,
    memory_type: Option<String>,
    status: Option<String>,
    #[serde(default)]
    sensitive: bool,
    written_by: Option<String>,
    confidence: Option<f64>,
    valid_from: Option<String>,
    valid_until: Option<String>,
    updated_at: Option<String>,
    subject: Option<String>,
    predicate: Option<String>,
    object: Option<String>,
    superseded_by: Option<String>,
    source_capture_id: Option<String>,
    capture_id: Option<String>,
    doc_id: Option<String>,
}

fn writer(w: Option<&str>) -> Writer {
    match w.map(|w| w.split(':').next().unwrap_or("")) {
        Some("human") => Writer::Human,
        Some("model") => Writer::Model,
        Some("hook") => Writer::Hook,
        Some("importer") => Writer::Importer,
        _ => Writer::Unknown,
    }
}

fn state(status: Option<&str>) -> MemoryState {
    match status {
        Some("active") => MemoryState::Active,
        Some("dormant") => MemoryState::Dormant,
        Some("superseded") => MemoryState::Superseded,
        _ => MemoryState::Unknown,
    }
}

/// Parse one envelope. `offset` is the request offset, used to derive the next page.
pub fn parse_search(json: &[u8], offset: u32) -> Result<MemoryPage, SourceReadError> {
    let env: Envelope = serde_json::from_slice(json).map_err(|_| SourceReadError::Unavailable)?;
    let records: Vec<MemoryRecord> = env
        .memories
        .into_iter()
        .map(|h| {
            let m = h.memory;
            MemoryRecord {
                id: m.id,
                kind: m.memory_type.unwrap_or_else(|| "unclassified".into()),
                content: if m.sensitive { None } else { m.content },
                redacted: m.sensitive,
                state: state(m.status.as_deref()),
                writer: writer(m.written_by.as_deref()),
                confidence: m.confidence,
                valid_from: m.valid_from,
                valid_until: m.valid_until,
                updated_at: m.updated_at,
                subject: m.subject,
                predicate: m.predicate,
                object: m.object,
                superseded_by: m.superseded_by,
                source_ref: m.source_capture_id.or(m.capture_id).or(m.doc_id),
            }
        })
        .collect();
    let seen = offset.saturating_add(env.returned.max(records.len() as u32));
    let next_offset = (seen < env.total_candidates && !records.is_empty()).then_some(seen);
    let mut trimmed_ids = env.trimmed_ids;
    if trimmed_ids.is_empty() && env.trimmed > 0 {
        // One marker, not one invented id per omitted result: a tiny input must not allocate a lot.
        trimmed_ids.push(format!("unnamed:{}", env.trimmed));
    }
    Ok(MemoryPage {
        records,
        trimmed_ids,
        next_offset,
    })
}
