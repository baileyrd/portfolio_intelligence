//! Parse authorized export artifacts into [`ImportBatch`]es (#1033, M4.1). Pure: no files, no network.
//!
//! Only `conversations.json` from a ChatGPT data export is understood; its Project and full-history
//! operations are unsupported, so nothing here claims coverage beyond the bytes supplied.
use portfolio_domain::knowledge::{
    check_scope, push_pieces, sha256_hex, Chunk, Coverage, ExportFormat, ImportBatch, ImportError,
    ImportLimits, KnowledgeDocument, CHUNKER,
};
use portfolio_domain::source::SourceScope;
use serde::de::{IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer as _};
use serde_json::value::RawValue;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Eq, PartialEq)]
pub struct ParsedExport {
    pub batch: ImportBatch,
    /// Conversations with no text messages: still stored as present documents with no chunks
    /// (their bytes and presence matter for reconciliation), and listed here for the reviewer.
    pub skipped_empty: Vec<String>,
}

#[derive(Deserialize)]
struct Conversation {
    id: Option<String>,
    title: Option<String>,
    create_time: Option<f64>,
    update_time: Option<f64>,
    #[serde(default)]
    mapping: BTreeMap<String, Node>,
}

#[derive(Deserialize)]
struct Node {
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    author: Option<Author>,
    create_time: Option<f64>,
    content: Option<Content>,
}

#[derive(Deserialize)]
struct Author {
    role: Option<String>,
}

#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    parts: Vec<serde_json::Value>,
}

/// Parse a `conversations.json` artifact. `coverage` is the operator's claim, never inferred.
pub fn parse_chatgpt_conversations(
    scope: &SourceScope,
    bytes: &[u8],
    coverage: Coverage,
    limits: ImportLimits,
) -> Result<ParsedExport, ImportError> {
    check_scope(scope)?;
    if bytes.len() > limits.max_bytes {
        return Err(ImportError::TooLarge);
    }
    let raw = raw_conversations(bytes, limits.max_documents)?;
    if raw.is_empty() {
        return Err(ImportError::Empty);
    }
    let mut documents = Vec::new();
    let mut skipped_empty = Vec::new();
    let mut ids = BTreeSet::new();
    for item in &raw {
        let conv: Conversation =
            serde_json::from_str(item.get()).map_err(|_| ImportError::Malformed)?;
        let id = conv
            .id
            .clone()
            .filter(|i| !i.is_empty())
            .ok_or(ImportError::Malformed)?;
        if !ids.insert(id.clone()) {
            return Err(ImportError::DuplicateSourceId);
        }
        let chunks = conversation_chunks(&conv, limits)?;
        if chunks.is_empty() {
            skipped_empty.push(id.clone());
        }
        let original = item.get().as_bytes().to_vec();
        let document = KnowledgeDocument {
            scope: scope.clone(),
            source_id: id,
            format: ExportFormat::ChatGptConversations,
            title: conv.title.filter(|t| !t.is_empty()),
            created_at: conv.create_time.and_then(rfc3339),
            updated_at: conv.update_time.and_then(rfc3339),
            sha256: sha256_hex(&original),
            chunker: CHUNKER.to_string(),
            chunks,
        };
        documents.push((document, original));
    }
    Ok(ParsedExport {
        batch: ImportBatch {
            artifact_sha256: sha256_hex(bytes),
            coverage,
            documents,
        },
        skipped_empty,
    })
}

/// Top-level array elements, read one at a time: the element after the `max` budget is skipped,
/// never boxed, so memory is bounded by the budget rather than by the input's element count.
fn raw_conversations(bytes: &[u8], max: usize) -> Result<Vec<Box<RawValue>>, ImportError> {
    struct Seq<'a>(usize, &'a Cell<bool>);
    impl<'de> Visitor<'de> for Seq<'_> {
        type Value = Vec<Box<RawValue>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an array of conversations")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while out.len() < self.0 {
                match seq.next_element::<Box<RawValue>>()? {
                    Some(v) => out.push(v),
                    None => return Ok(out),
                }
            }
            // Over budget: keep validating the rest (without retaining it) so a malformed suffix
            // still reports `Malformed`; the budget error is chosen only after the whole input parsed.
            while seq.next_element::<IgnoredAny>()?.is_some() {
                self.1.set(true);
            }
            Ok(out)
        }
    }
    let over = Cell::new(false);
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let parsed = de
        .deserialize_seq(Seq(max, &over))
        .and_then(|v| de.end().map(|()| v));
    match parsed {
        Ok(_) if over.get() => Err(ImportError::TooManyDocuments),
        Ok(v) => Ok(v),
        Err(_) => Err(ImportError::Malformed),
    }
}

/// Text messages in time order (then id); non-text parts are ignored, not guessed at.
fn conversation_chunks(
    conv: &Conversation,
    limits: ImportLimits,
) -> Result<Vec<Chunk>, ImportError> {
    let mut msgs: Vec<(f64, String, String, String)> = Vec::new();
    for node in conv.mapping.values() {
        let Some(m) = &node.message else { continue };
        let text = m
            .content
            .iter()
            .flat_map(|c| &c.parts)
            .filter_map(|p| p.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if text.trim().is_empty() {
            continue;
        }
        let id =
            m.id.clone()
                .filter(|i| !i.is_empty())
                .ok_or(ImportError::Malformed)?;
        let role = m
            .author
            .as_ref()
            .and_then(|a| a.role.clone())
            .unwrap_or_else(|| "unknown".into());
        msgs.push((m.create_time.unwrap_or(f64::MAX), id, role, text));
    }
    msgs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut out = Vec::new();
    for (_, id, role, text) in msgs {
        push_pieces(&mut out, &text, limits, |o| match o {
            0 => format!("message:{id}/{role}"),
            o => format!("message:{id}/{role}@{o}"),
        })?;
    }
    Ok(out)
}

/// Unix seconds to RFC 3339 UTC; `None` for non-finite or out-of-range values (unknown, not "now").
fn rfc3339(secs: f64) -> Option<String> {
    if !secs.is_finite() || !(0.0..=253_402_300_799.0).contains(&secs) {
        return None;
    }
    let s = secs.floor() as i64;
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    Some(format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    ))
}

/// Wrap one Markdown file as a single-document batch.
pub fn parse_markdown(
    scope: &SourceScope,
    source_id: &str,
    bytes: &[u8],
    coverage: Coverage,
    limits: ImportLimits,
) -> Result<ImportBatch, ImportError> {
    let document = portfolio_domain::knowledge::markdown_document(scope, source_id, bytes, limits)?;
    Ok(ImportBatch {
        artifact_sha256: sha256_hex(bytes),
        coverage,
        documents: vec![(document, bytes.to_vec())],
    })
}

#[cfg(test)]
mod tests {
    use super::rfc3339;

    #[test]
    fn epoch_formats_as_utc() {
        assert_eq!(rfc3339(0.0).unwrap(), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_700_000_000.9).unwrap(), "2023-11-14T22:13:20Z");
        assert_eq!(rfc3339(f64::NAN), None);
        assert_eq!(rfc3339(-1.0), None);
    }
}
