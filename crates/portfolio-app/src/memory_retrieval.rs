//! Bounded, read-only retrieval of memories with citations (#1034, M4.2).
//!
//! The service is authoritative and may be unavailable, partial or changed since last read; every
//! gap is reported, never turned into an empty success. No private store is read or copied.
use portfolio_domain::memory::{
    epoch_seconds, mark_conflicts, scrub, Citation, MemoryRecord, MemoryState, OriginalStatus,
};
use portfolio_domain::source::{
    SourceCapabilities, SourceCapability, SourceReadError, SourceScope,
};
use std::num::NonZeroU16;

/// One search request. Sensitive and raw material is never requestable through this port.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemorySearch<'a> {
    pub scope: &'a SourceScope,
    pub query: &'a str,
    pub limit: u32,
    pub offset: u32,
    pub include_dormant: bool,
    pub include_expired: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MemoryPage {
    pub records: Vec<MemoryRecord>,
    /// Ids the service found but could not fit in its budget.
    pub trimmed_ids: Vec<String>,
    pub next_offset: Option<u32>,
}

/// Original read for one record. `Ok(None)` means the service has no such original.
pub trait MemoryPort {
    fn capabilities(&self, scope: &SourceScope) -> Result<SourceCapabilities, SourceReadError>;
    fn search(&self, request: &MemorySearch) -> Result<MemoryPage, SourceReadError>;
    /// SHA-256 of the record's original source, or `None` when the service no longer has it.
    fn original_sha256(
        &self,
        scope: &SourceScope,
        source_ref: &str,
    ) -> Result<Option<String>, SourceReadError>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Budget {
    pub max_records: usize,
    pub max_pages: usize,
    pub page_limit: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RetrievalGap {
    /// Stopped at the record or page budget with more available.
    Truncated,
    /// The service trimmed hits it could not fit in its own budget.
    ServiceTrimmed,
    /// A later page failed; earlier pages are still returned.
    PageFailed(SourceReadError),
    /// `as_of` is not a readable time, so no record could be expired.
    UnreadableAsOf,
    /// A record's `valid_until` is not a readable time, so its expiry is unknown.
    UnreadableValidity,
}

#[derive(Debug, PartialEq)]
pub struct Hit {
    pub record: MemoryRecord,
    pub citation: Citation,
}

#[derive(Debug, PartialEq)]
pub struct Retrieval {
    /// Active first, then conflicting, expired, dormant; each group in service order.
    pub hits: Vec<Hit>,
    pub gaps: Vec<RetrievalGap>,
}

fn rank(s: MemoryState) -> u8 {
    match s {
        MemoryState::Active => 0,
        MemoryState::Conflicting => 1,
        MemoryState::Expired => 2,
        MemoryState::Dormant | MemoryState::Superseded => 3,
        MemoryState::Unknown => 4,
    }
}

/// Negotiate, page within `budget`, expire by `as_of`, redact, mark conflicts and cite.
/// Fails only when negotiation or the first page fails.
pub fn retrieve(
    port: &impl MemoryPort,
    scope: &SourceScope,
    query: &str,
    as_of: &str,
    include_dormant: bool,
    budget: Budget,
) -> Result<Retrieval, SourceReadError> {
    let accepted = [NonZeroU16::MIN];
    let required = [
        SourceCapability::ListReferences,
        SourceCapability::CursorPagination,
        SourceCapability::RevisionIdentifiers,
    ];
    port.capabilities(scope)?
        .negotiate(scope, &accepted, &required)?;
    let now = epoch_seconds(as_of);
    let mut records: Vec<MemoryRecord> = Vec::new();
    let mut gaps = Vec::new();
    let mut offset = 0;
    if budget.max_pages == 0 {
        // Nothing was searched: say so rather than report an empty, complete result.
        gaps.push(RetrievalGap::Truncated);
    }
    for page_no in 0..budget.max_pages {
        let request = MemorySearch {
            scope,
            query,
            limit: budget.page_limit,
            offset,
            include_dormant,
            include_expired: true,
        };
        let page = match port.search(&request) {
            Ok(p) => p,
            Err(e) if page_no == 0 => return Err(e),
            Err(e) => {
                gaps.push(RetrievalGap::PageFailed(e));
                break;
            }
        };
        if !page.trimmed_ids.is_empty() && !gaps.contains(&RetrievalGap::ServiceTrimmed) {
            gaps.push(RetrievalGap::ServiceTrimmed);
        }
        records.extend(page.records);
        match page.next_offset {
            Some(next) if next > offset && records.len() < budget.max_records => offset = next,
            Some(_) => {
                gaps.push(RetrievalGap::Truncated);
                break;
            }
            None => break,
        }
        if page_no + 1 == budget.max_pages {
            gaps.push(RetrievalGap::Truncated);
        }
    }
    if records.len() > budget.max_records {
        records.truncate(budget.max_records);
        if !gaps.contains(&RetrievalGap::Truncated) {
            gaps.push(RetrievalGap::Truncated);
        }
    }
    if now.is_none() {
        gaps.push(RetrievalGap::UnreadableAsOf);
    }
    let unreadable = |r: &MemoryRecord| {
        r.valid_until
            .as_deref()
            .is_some_and(|u| epoch_seconds(u).is_none())
    };
    if records.iter().any(unreadable) {
        gaps.push(RetrievalGap::UnreadableValidity);
    }
    for r in &mut records {
        classify(r, now);
    }
    mark_conflicts(&mut records);
    records.iter_mut().for_each(redact);
    records.retain(|r| include_dormant || r.state != MemoryState::Dormant);
    records.sort_by_key(|r| rank(r.state));
    let hits = records.into_iter().map(|r| hit(port, scope, r)).collect();
    Ok(Retrieval { hits, gaps })
}

/// Expire by time and never trust unknown states.
fn classify(r: &mut MemoryRecord, now: Option<i64>) {
    let past = |u: &Option<String>| match (u.as_deref().and_then(epoch_seconds), now) {
        (Some(until), Some(now)) => until < now,
        _ => false,
    };
    if r.state == MemoryState::Active && past(&r.valid_until) {
        r.state = MemoryState::Expired;
    }
    if r.superseded_by.is_some() && r.state == MemoryState::Active {
        r.state = MemoryState::Superseded;
    }
}

/// Redact before a record leaves `retrieve`; runs after conflict marking, which needs the original
/// structured values (two different secret-looking objects must still disagree).
fn redact(r: &mut MemoryRecord) {
    let clean = |v: Option<String>| {
        if r.redacted {
            None
        } else {
            v.map(|t| scrub(&t))
        }
    };
    r.content = clean(r.content.take());
    r.subject = clean(r.subject.take());
    r.predicate = clean(r.predicate.take());
    r.object = clean(r.object.take());
}

fn hit(port: &impl MemoryPort, scope: &SourceScope, record: MemoryRecord) -> Hit {
    let original = match record.source_ref.as_deref() {
        None => OriginalStatus::NoSource,
        Some(src) => match port.original_sha256(scope, src) {
            Ok(Some(sha256)) => OriginalStatus::Found { sha256 },
            Ok(None) => OriginalStatus::Missing,
            Err(_) => OriginalStatus::Unavailable,
        },
    };
    let citation = Citation {
        scope: scope.clone(),
        memory_id: record.id.clone(),
        revision: record.updated_at.clone(),
        writer: record.writer,
        state: record.state,
        original,
    };
    Hit { record, citation }
}
