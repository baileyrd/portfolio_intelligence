//! Read-only listing of imported knowledge (U3a, D112-D115). Metadata only: titles, times, digests,
//! revision counts and tombstones. Document text is not returned here. The caller has already
//! decided which scopes the grant allows; this module never widens that.
use crate::knowledge_import::KnowledgeStore;
use portfolio_domain::knowledge::ImportError;
use portfolio_domain::memory::MemoryRecord;
use portfolio_domain::source::{SourceKind, SourceScope};
use serde::{Deserialize, Serialize};

/// Contract of the listing returned to callers.
pub const CONTRACT: &str = "portfolio-knowledge-read-v1";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionRow {
    pub sha256: String,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentRow {
    pub source_id: String,
    pub title: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub chunks: usize,
    pub tombstoned: bool,
    /// Oldest first; earlier revisions are kept, never rewritten.
    pub revisions: Vec<RevisionRow>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeListing {
    pub scope: String,
    /// Import coverage is not stored with the documents, so it is never claimed.
    pub coverage: String,
    pub documents: Vec<DocumentRow>,
}

/// Contract of the memory listing.
pub const MEMORY_CONTRACT: &str = "portfolio-memory-read-v1";

/// What `knowledge-read` prints. `observed_at` is when the store was read, so a saved copy shows its age.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeListing {
    pub contract: String,
    pub observed_at: String,
    pub scopes: Vec<ScopeListing>,
}

/// What `memory-read` prints for one operator-labelled search file.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryListing {
    pub contract: String,
    pub observed_at: String,
    pub scope: String,
    pub memories: Vec<MemoryRecord>,
    #[serde(default)]
    pub trimmed_ids: Vec<String>,
    #[serde(default)]
    pub next_offset: Option<u32>,
}

/// List one scope, tombstoned documents included and marked. A scope with no documents lists as
/// empty, the same answer as a scope that does not exist.
pub fn list_scope(
    store: &impl KnowledgeStore,
    scope_id: &str,
) -> Result<ScopeListing, ImportError> {
    let scope = SourceScope {
        source: SourceKind::ConversationExport,
        id: scope_id.to_string(),
    };
    let mut documents = Vec::new();
    for id in store.all_ids(&scope)? {
        let Some(record) = store.record(&scope, &id)? else {
            continue;
        };
        let Some(current) = record.current() else {
            continue;
        };
        let d = &current.document;
        documents.push(DocumentRow {
            source_id: id,
            title: d.title.clone(),
            created_at: d.created_at.clone(),
            updated_at: d.updated_at.clone(),
            chunks: d.chunks.len(),
            tombstoned: record.tombstoned,
            revisions: record
                .revisions
                .iter()
                .map(|r| RevisionRow {
                    sha256: r.document.sha256.clone(),
                    updated_at: r.document.updated_at.clone(),
                })
                .collect(),
        });
    }
    Ok(ScopeListing {
        scope: scope_id.to_string(),
        coverage: "not recorded".to_string(),
        documents,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge_import::{MemoryKnowledgeStore, Revision};
    use portfolio_domain::knowledge::{ExportFormat, KnowledgeDocument};

    fn doc(scope: &str, id: &str, sha: &str) -> Revision {
        Revision {
            document: KnowledgeDocument {
                scope: SourceScope {
                    source: SourceKind::ConversationExport,
                    id: scope.into(),
                },
                source_id: id.into(),
                format: ExportFormat::Markdown,
                title: Some(format!("T {id}")),
                created_at: None,
                updated_at: Some("2026-01-01T00:00:00Z".into()),
                sha256: sha.into(),
                chunker: "test".into(),
                chunks: vec![],
            },
            original: None,
        }
    }

    #[test]
    fn lists_revisions_and_tombstones_and_only_the_named_scope() {
        let mut s = MemoryKnowledgeStore::default();
        s.put_revision(doc("a", "d1", "x1")).unwrap();
        s.put_revision(doc("a", "d1", "x2")).unwrap();
        s.put_revision(doc("a", "d2", "y")).unwrap();
        s.put_revision(doc("b", "other", "z")).unwrap();
        let a = SourceScope {
            source: SourceKind::ConversationExport,
            id: "a".into(),
        };
        s.set_tombstone(&a, "d2", true).unwrap();
        let l = list_scope(&s, "a").unwrap();
        assert_eq!(l.documents.len(), 2);
        assert_eq!(l.documents[0].revisions.len(), 2);
        assert!(!l.documents[0].tombstoned && l.documents[1].tombstoned);
        assert_eq!(l.coverage, "not recorded");
        assert!(list_scope(&s, "missing").unwrap().documents.is_empty());
    }
}
