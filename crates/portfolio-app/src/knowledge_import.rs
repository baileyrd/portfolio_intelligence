//! Idempotent, cancellable import of authorized exports into a knowledge store (#1033, M4.1).
//!
//! Repeat imports of identical bytes change nothing. A changed document adds a revision and keeps
//! the old one. Documents leave the active set only by an explicit tombstone, or when the operator
//! asserts `Coverage::Complete`; an export of unknown coverage never deletes anything (no assumption
//! of complete history).
use portfolio_domain::knowledge::{
    sha256_hex, Coverage, ImportBatch, ImportError, KnowledgeDocument, Retention,
};
use portfolio_domain::source::SourceScope;
use std::collections::BTreeMap;

/// One stored revision: the parsed document (which carries the source digest) and, only when the
/// operator opted in (`Retention::KeepOriginal`), its exact original bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Revision {
    pub document: KnowledgeDocument,
    pub original: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Record {
    /// Oldest first; never rewritten or dropped.
    pub revisions: Vec<Revision>,
    pub tombstoned: bool,
}

impl Record {
    pub fn current(&self) -> Option<&Revision> {
        self.revisions.last()
    }
}

/// Where imported documents live. Implementations must keep `put_revision` append-only, and
/// `put_revision` (which also clears the tombstone) must be atomic: a failure stores nothing.
/// Storage failures are `ImportError::Store`, never swallowed.
pub trait KnowledgeStore {
    fn record(&self, scope: &SourceScope, source_id: &str) -> Result<Option<Record>, ImportError>;
    fn put_revision(&mut self, revision: Revision) -> Result<(), ImportError>;
    fn set_tombstone(
        &mut self,
        scope: &SourceScope,
        source_id: &str,
        tombstoned: bool,
    ) -> Result<(), ImportError>;
    fn active_ids(&self, scope: &SourceScope) -> Result<Vec<String>, ImportError>;
    /// Every document id in the scope, tombstoned ones included, in id order (read-only listing).
    fn all_ids(&self, scope: &SourceScope) -> Result<Vec<String>, ImportError>;
}

#[derive(Default)]
pub struct MemoryKnowledgeStore(BTreeMap<(String, String), Record>);

fn key(scope: &SourceScope, id: &str) -> (String, String) {
    (scope.id.clone(), id.to_string())
}

impl KnowledgeStore for MemoryKnowledgeStore {
    fn record(&self, scope: &SourceScope, id: &str) -> Result<Option<Record>, ImportError> {
        Ok(self.0.get(&key(scope, id)).cloned())
    }
    fn put_revision(&mut self, revision: Revision) -> Result<(), ImportError> {
        let k = key(&revision.document.scope, &revision.document.source_id);
        let record = self.0.entry(k).or_default();
        record.revisions.push(revision);
        record.tombstoned = false;
        Ok(())
    }
    fn set_tombstone(
        &mut self,
        scope: &SourceScope,
        id: &str,
        tombstoned: bool,
    ) -> Result<(), ImportError> {
        if let Some(r) = self.0.get_mut(&key(scope, id)) {
            r.tombstoned = tombstoned;
        }
        Ok(())
    }
    fn all_ids(&self, scope: &SourceScope) -> Result<Vec<String>, ImportError> {
        Ok(self
            .0
            .keys()
            .filter(|(s, _)| *s == scope.id)
            .map(|(_, id)| id.clone())
            .collect())
    }
    fn active_ids(&self, scope: &SourceScope) -> Result<Vec<String>, ImportError> {
        Ok(self
            .0
            .iter()
            .filter(|((s, _), r)| *s == scope.id && !r.tombstoned)
            .map(|((_, id), _)| id.clone())
            .collect())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentOutcome {
    Added,
    Unchanged,
    /// Same source id, different bytes: a new revision was appended.
    Revised,
    /// A tombstoned document came back (same or new bytes).
    Restored,
}

/// How far an import got. Pass it back as `resume` to continue the same batch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkpoint {
    /// Digest of the scope, artifact and the ordered (source id, document digest) sequence, so a
    /// checkpoint only fits the batch and scope it came from.
    pub identity: String,
    /// Documents already processed, in batch order.
    pub done: usize,
}

fn identity(scope: &SourceScope, batch: &ImportBatch, retention: Retention) -> String {
    let mut text = format!("{}\n{}\n{retention:?}", scope.id, batch.artifact_sha256);
    for (doc, _) in &batch.documents {
        text.push_str(&format!("\n{}\n{}", doc.source_id, doc.sha256));
    }
    sha256_hex(text.as_bytes())
}

#[derive(Debug, Eq, PartialEq)]
pub struct ImportReport {
    pub outcomes: Vec<(String, DocumentOutcome)>,
    /// Active documents missing from a `Complete` batch, now tombstoned.
    pub tombstoned: Vec<String>,
    /// `Some` when cancelled before the end; the store holds only whole documents.
    pub cancelled_at: Option<Checkpoint>,
}

/// Import a batch. `cancel` is polled before each document; a cancelled import leaves every
/// processed document fully stored and none half-written, and returns a checkpoint.
pub fn import(
    store: &mut impl KnowledgeStore,
    scope: &SourceScope,
    batch: &ImportBatch,
    retention: Retention,
    resume: Option<&Checkpoint>,
    cancel: impl Fn() -> bool,
) -> Result<ImportReport, ImportError> {
    portfolio_domain::knowledge::check_scope(scope)?;
    let id = identity(scope, batch, retention);
    let start = match resume {
        Some(c) if c.identity == id && c.done <= batch.documents.len() => c.done,
        Some(_) => return Err(ImportError::StaleCheckpoint),
        None => 0,
    };
    let mut seen = std::collections::BTreeSet::new();
    for (doc, _) in &batch.documents {
        if &doc.scope != scope || !seen.insert(doc.source_id.as_str()) {
            return Err(if &doc.scope != scope {
                ImportError::WrongScopeKind
            } else {
                ImportError::DuplicateSourceId
            });
        }
    }
    let mut report = ImportReport {
        outcomes: Vec::new(),
        tombstoned: Vec::new(),
        cancelled_at: None,
    };
    for (i, (doc, original)) in batch.documents.iter().enumerate().skip(start) {
        if cancel() {
            report.cancelled_at = Some(Checkpoint {
                identity: id,
                done: i,
            });
            return Ok(report);
        }
        let outcome = apply(store, doc, original, retention)?;
        report.outcomes.push((doc.source_id.clone(), outcome));
    }
    if batch.coverage == Coverage::Complete {
        for id in store.active_ids(scope)? {
            if !seen.contains(id.as_str()) {
                store.set_tombstone(scope, &id, true)?;
                report.tombstoned.push(id);
            }
        }
    }
    Ok(report)
}

fn apply(
    store: &mut impl KnowledgeStore,
    doc: &KnowledgeDocument,
    original: &[u8],
    retention: Retention,
) -> Result<DocumentOutcome, ImportError> {
    let existing = store.record(&doc.scope, &doc.source_id)?;
    let same = existing
        .as_ref()
        .and_then(Record::current)
        .is_some_and(|r| r.document.sha256 == doc.sha256 && r.document.chunker == doc.chunker);
    let tombstoned = existing.as_ref().is_some_and(|r| r.tombstoned);
    let outcome = match (&existing, same, tombstoned) {
        (None, _, _) => DocumentOutcome::Added,
        (Some(_), true, false) => return Ok(DocumentOutcome::Unchanged),
        (Some(_), _, true) => DocumentOutcome::Restored,
        (Some(_), false, false) => DocumentOutcome::Revised,
    };
    if same {
        store.set_tombstone(&doc.scope, &doc.source_id, false)?;
    } else {
        store.put_revision(Revision {
            document: doc.clone(),
            original: (retention == Retention::KeepOriginal).then(|| original.to_vec()),
        })?;
    }
    Ok(outcome)
}

/// Explicit source deletion: mark inactive but keep every revision and its bytes.
pub fn tombstone(
    store: &mut impl KnowledgeStore,
    scope: &SourceScope,
    source_id: &str,
) -> Result<bool, ImportError> {
    if store.record(scope, source_id)?.is_none() {
        return Ok(false);
    }
    store.set_tombstone(scope, source_id, true)?;
    Ok(true)
}
