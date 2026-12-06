//! Authorized conversation/Markdown export documents (#1033, M4.1).
//!
//! Imported text is untrusted evidence, never instructions (D11). Nothing here assumes the export is
//! complete history: coverage is declared by the operator, never inferred, and absent fields stay `None`.
use crate::source::{SourceKind, SourceScope};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Analyzer identity; recorded so a changed chunker cannot silently reuse old locators.
pub const CHUNKER: &str = "knowledge-chunks/1";

/// Approved export formats. Anything else is `Unsupported`, never guessed.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// UTF-8 Markdown or plain text; one document per file.
    Markdown,
    /// ChatGPT data-export `conversations.json`: a JSON array of conversations.
    ChatGptConversations,
}

/// Whether the artifact claims to list every document in its scope.
/// Only `Complete`, asserted by the operator, may tombstone documents absent from a batch.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Coverage {
    #[default]
    Unknown,
    Complete,
}

/// Whether the original export bytes are kept next to the extracted records.
/// Records and the source digest are always stored; bytes only on explicit opt-in (D95).
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Retention {
    /// Extracted records and the SHA-256 of the source only; no raw payload is stored.
    #[default]
    DigestOnly,
    /// Also keep each document's original bytes, checked against the digest on read.
    KeepOriginal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImportLimits {
    pub max_bytes: usize,
    pub max_documents: usize,
    pub max_chunks_per_document: usize,
    pub max_chunk_bytes: usize,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self {
            max_bytes: 64 * 1024 * 1024,
            max_documents: 10_000,
            max_chunks_per_document: 5_000,
            max_chunk_bytes: 4_096,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Chunk {
    pub index: u32,
    /// Position inside the original document, e.g. `L3-L9` or `message:abc`.
    pub locator: String,
    pub text: String,
    pub sha256: String,
}

/// One source document, with the exact bytes it came from identified by digest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeDocument {
    pub scope: SourceScope,
    /// Source-supplied identity; opaque and unique within the scope.
    pub source_id: String,
    pub format: ExportFormat,
    pub title: Option<String>,
    /// RFC 3339 times as the source gave them; `None` means unknown, never "now".
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    /// SHA-256 of the document's original bytes.
    pub sha256: String,
    pub chunker: String,
    pub chunks: Vec<Chunk>,
}

/// All documents of one artifact. `original` is exactly the bytes supplied.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportBatch {
    pub artifact_sha256: String,
    pub coverage: Coverage,
    /// Each document with its own original bytes.
    pub documents: Vec<(KnowledgeDocument, Vec<u8>)>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportError {
    WrongScopeKind,
    TooLarge,
    TooManyDocuments,
    TooManyChunks,
    Empty,
    Malformed,
    InvalidUtf8,
    DuplicateSourceId,
    /// A resume checkpoint belongs to a different artifact.
    StaleCheckpoint,
    /// The store could not read or write (I/O, corruption, foreign file).
    Store,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn check_scope(scope: &SourceScope) -> Result<(), ImportError> {
    if scope.source == SourceKind::ConversationExport && !scope.id.is_empty() {
        Ok(())
    } else {
        Err(ImportError::WrongScopeKind)
    }
}

pub fn chunk(index: u32, locator: String, text: String) -> Chunk {
    Chunk {
        index,
        locator,
        sha256: sha256_hex(text.as_bytes()),
        text,
    }
}

/// Append `text` as chunks of at most `max_chunk_bytes`, failing before any chunk beyond the
/// per-document budget is allocated. `locator(offset)` names each piece.
pub fn push_pieces(
    out: &mut Vec<Chunk>,
    text: &str,
    limits: ImportLimits,
    locator: impl Fn(usize) -> String,
) -> Result<(), ImportError> {
    for (offset, piece) in pieces(text, limits.max_chunk_bytes) {
        if out.len() >= limits.max_chunks_per_document {
            return Err(ImportError::TooManyChunks);
        }
        out.push(chunk(out.len() as u32, locator(offset), piece.to_string()));
    }
    Ok(())
}

/// Split Markdown into blank-line separated blocks with 1-based line locators. A block over
/// `max_chunk_bytes` is cut at char boundaries and its pieces carry a byte offset (`L5@4096`).
pub fn chunk_markdown(text: &str, limits: ImportLimits) -> Result<Vec<Chunk>, ImportError> {
    let mut out: Vec<Chunk> = Vec::new();
    let mut block = String::new();
    let (mut start, mut last) = (0usize, 0usize);
    let mut flush = |block: &mut String, start: usize, last: usize| -> Result<(), ImportError> {
        if block.is_empty() {
            return Ok(());
        }
        push_pieces(&mut out, block, limits, |o| match (o, start == last) {
            (0, false) => format!("L{start}-L{last}"),
            (0, true) => format!("L{start}"),
            (o, _) => format!("L{start}@{o}"),
        })?;
        block.clear();
        Ok(())
    };
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        if line.trim().is_empty() {
            flush(&mut block, start, last)?;
        } else {
            if block.is_empty() {
                start = n;
            } else {
                block.push('\n');
            }
            block.push_str(line);
            last = n;
        }
    }
    flush(&mut block, start, last)?;
    if out.is_empty() {
        return Err(ImportError::Empty);
    }
    Ok(out)
}

/// Pieces of at most `max` bytes, cut on char boundaries, with their byte offsets. Lazy: nothing
/// is allocated for pieces the caller never asks for.
pub fn pieces(s: &str, max: usize) -> impl Iterator<Item = (usize, &str)> {
    let max = max.max(4);
    let mut at = 0;
    std::iter::from_fn(move || {
        if at >= s.len() {
            return None;
        }
        let mut end = (at + max).min(s.len());
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        let piece = (at, &s[at..end]);
        at = end;
        Some(piece)
    })
}

/// Markdown document from raw bytes. No timestamps are invented.
pub fn markdown_document(
    scope: &SourceScope,
    source_id: &str,
    bytes: &[u8],
    limits: ImportLimits,
) -> Result<KnowledgeDocument, ImportError> {
    check_scope(scope)?;
    if bytes.len() > limits.max_bytes {
        return Err(ImportError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::InvalidUtf8)?;
    Ok(KnowledgeDocument {
        scope: scope.clone(),
        source_id: source_id.to_string(),
        format: ExportFormat::Markdown,
        title: None,
        created_at: None,
        updated_at: None,
        sha256: sha256_hex(bytes),
        chunker: CHUNKER.to_string(),
        chunks: chunk_markdown(text, limits)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> SourceScope {
        SourceScope {
            source: SourceKind::ConversationExport,
            id: "export-1".into(),
        }
    }

    #[test]
    fn markdown_chunks_carry_line_locators() {
        let doc = markdown_document(
            &scope(),
            "a.md",
            b"# T\nintro\n\n\nbody\n",
            Default::default(),
        )
        .unwrap();
        let loc: Vec<_> = doc.chunks.iter().map(|c| c.locator.as_str()).collect();
        assert_eq!(loc, ["L1-L2", "L5"]);
        assert_eq!(doc.sha256, sha256_hex(b"# T\nintro\n\n\nbody\n"));
        assert!(doc.created_at.is_none());
    }

    #[test]
    fn long_block_splits_on_char_boundaries() {
        let limits = ImportLimits {
            max_chunk_bytes: 5,
            ..Default::default()
        };
        let doc = markdown_document(&scope(), "a.md", "ééééé".as_bytes(), limits).unwrap();
        assert!(doc.chunks.iter().all(|c| c.text.len() <= 5));
        assert_eq!(doc.chunks[1].locator, "L1@4");
        let joined: String = doc.chunks.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(joined, "ééééé");
    }

    #[test]
    fn rejects_bad_input_explicitly() {
        let l = ImportLimits {
            max_bytes: 4,
            ..Default::default()
        };
        assert_eq!(
            markdown_document(&scope(), "a", b"12345", l),
            Err(ImportError::TooLarge)
        );
        assert_eq!(
            markdown_document(&scope(), "a", &[0xff, 0xfe], Default::default()),
            Err(ImportError::InvalidUtf8)
        );
        assert_eq!(
            markdown_document(&scope(), "a", b" \n\n", Default::default()),
            Err(ImportError::Empty)
        );
        let wrong = SourceScope {
            source: SourceKind::Ledger,
            id: "x".into(),
        };
        assert_eq!(
            markdown_document(&wrong, "a", b"x", Default::default()),
            Err(ImportError::WrongScopeKind)
        );
        let many = ImportLimits {
            max_chunks_per_document: 1,
            ..Default::default()
        };
        assert_eq!(
            markdown_document(&scope(), "a", b"a\n\nb\n\nc", many),
            Err(ImportError::TooManyChunks)
        );
    }
}
