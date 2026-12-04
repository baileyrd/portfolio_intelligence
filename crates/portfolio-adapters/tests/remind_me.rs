use portfolio_adapters::remind_me::parse_search;
use portfolio_app::memory_retrieval::*;
use portfolio_domain::memory::*;
use portfolio_domain::source::*;
use std::num::NonZeroU16;

const P1: &[u8] = include_bytes!("../../../fixtures/remind_me/search-page-1.json");
const P2: &[u8] = include_bytes!("../../../fixtures/remind_me/search-page-2.json");

fn scope() -> SourceScope {
    SourceScope {
        source: SourceKind::RemindMe,
        id: "mem-1".into(),
    }
}

struct Fake {
    caps: Result<SourceCapabilities, SourceReadError>,
    pages: Vec<Result<&'static [u8], SourceReadError>>,
    originals: Vec<(&'static str, Result<Option<String>, SourceReadError>)>,
}

impl Fake {
    fn ok() -> Self {
        let caps = SourceCapabilities {
            scope: scope(),
            versions: vec![SourceVersion {
                major: NonZeroU16::MIN,
                capabilities: vec![
                    SourceCapability::ListReferences,
                    SourceCapability::CursorPagination,
                    SourceCapability::RevisionIdentifiers,
                ],
            }],
        };
        Self {
            caps: Ok(caps),
            pages: vec![Ok(P1), Ok(P2)],
            originals: vec![("cap-1", Ok(Some("ab".repeat(32)))), ("doc-gone", Ok(None))],
        }
    }
}

impl MemoryPort for Fake {
    fn capabilities(&self, _: &SourceScope) -> Result<SourceCapabilities, SourceReadError> {
        self.caps.clone()
    }
    fn search(&self, r: &MemorySearch) -> Result<MemoryPage, SourceReadError> {
        let i = (r.offset / 3) as usize;
        match self.pages.get(i).ok_or(SourceReadError::InvalidCursor)? {
            Ok(b) => parse_search(b, r.offset),
            Err(e) => Err(*e),
        }
    }
    fn original_sha256(&self, _: &SourceScope, s: &str) -> Result<Option<String>, SourceReadError> {
        self.originals
            .iter()
            .find(|o| o.0 == s)
            .map(|o| o.1.clone())
            .unwrap_or(Err(SourceReadError::Unavailable))
    }
}

const BUDGET: Budget = Budget {
    max_records: 50,
    max_pages: 5,
    page_limit: 3,
};
const NOW: &str = "2026-11-30T00:00:00Z";

fn ids(r: &Retrieval) -> Vec<(&str, MemoryState)> {
    r.hits
        .iter()
        .map(|h| (h.record.id.as_str(), h.record.state))
        .collect()
}

#[test]
fn states_conflicts_redaction_and_citations() {
    let r = retrieve(&Fake::ok(), &scope(), "parser", NOW, false, BUDGET).unwrap();
    use MemoryState::*;
    assert_eq!(
        ids(&r),
        [
            ("m-e", Active),
            ("m-a", Conflicting),
            ("m-b", Conflicting),
            ("m-c", Expired),
            ("m-f", Unknown)
        ]
    );
    assert_eq!(r.gaps, [RetrievalGap::ServiceTrimmed]);
    let by = |id: &str| r.hits.iter().find(|h| h.record.id == id).unwrap();
    assert_eq!(
        by("m-c").record.content.as_deref(),
        Some("Use token [redacted] for CI.")
    );
    assert!(by("m-e").record.redacted && by("m-e").record.content.is_none());
    assert_eq!(
        by("m-a").citation.original,
        OriginalStatus::Found {
            sha256: "ab".repeat(32)
        }
    );
    assert_eq!(by("m-b").citation.original, OriginalStatus::Missing);
    assert_eq!(by("m-c").citation.original, OriginalStatus::NoSource);
    assert_eq!(by("m-a").citation.writer, Writer::Human);
    assert_eq!(by("m-b").citation.writer, Writer::Model);
    assert_eq!(
        by("m-a").citation.revision.as_deref(),
        Some("2026-11-01T10:00:00+00:00")
    );
}

#[test]
fn dormant_only_when_requested() {
    let r = retrieve(&Fake::ok(), &scope(), "q", NOW, true, BUDGET).unwrap();
    assert!(ids(&r).iter().any(|x| x == &("m-d", MemoryState::Dormant)));
}

#[test]
fn record_budget_and_page_budget_report_truncation() {
    let r = retrieve(
        &Fake::ok(),
        &scope(),
        "q",
        NOW,
        false,
        Budget {
            max_records: 2,
            ..BUDGET
        },
    )
    .unwrap();
    assert_eq!(r.hits.len(), 2);
    assert!(r.gaps.contains(&RetrievalGap::Truncated));
    let r = retrieve(
        &Fake::ok(),
        &scope(),
        "q",
        NOW,
        false,
        Budget {
            max_pages: 1,
            ..BUDGET
        },
    )
    .unwrap();
    assert!(r.gaps.contains(&RetrievalGap::Truncated));
}

#[test]
fn failures_are_distinct_not_empty() {
    let mut f = Fake::ok();
    f.caps = Err(SourceReadError::Unavailable);
    assert_eq!(
        retrieve(&f, &scope(), "q", NOW, false, BUDGET),
        Err(SourceReadError::Unavailable)
    );
    let mut f = Fake::ok();
    f.pages[0] = Err(SourceReadError::Unauthorized);
    assert_eq!(
        retrieve(&f, &scope(), "q", NOW, false, BUDGET),
        Err(SourceReadError::Unauthorized)
    );
    let mut f = Fake::ok();
    f.pages[1] = Err(SourceReadError::Unavailable);
    let r = retrieve(&f, &scope(), "q", NOW, false, BUDGET).unwrap();
    assert_eq!(r.hits.len(), 3);
    assert!(r
        .gaps
        .contains(&RetrievalGap::PageFailed(SourceReadError::Unavailable)));
    let mut f = Fake::ok();
    f.caps.as_mut().unwrap().versions[0].major = NonZeroU16::new(2).unwrap();
    assert_eq!(
        retrieve(&f, &scope(), "q", NOW, false, BUDGET),
        Err(SourceReadError::UnsupportedVersion)
    );
    let mut f = Fake::ok();
    f.caps.as_mut().unwrap().versions[0].capabilities.pop();
    assert_eq!(
        retrieve(&f, &scope(), "q", NOW, false, BUDGET),
        Err(SourceReadError::UnsupportedCapability)
    );
    let mut f = Fake::ok();
    f.originals[0].1 = Err(SourceReadError::Unavailable);
    let r = retrieve(&f, &scope(), "q", NOW, false, BUDGET).unwrap();
    let a = r.hits.iter().find(|h| h.record.id == "m-a").unwrap();
    assert_eq!(a.citation.original, OriginalStatus::Unavailable);
}

#[test]
fn malformed_envelope_is_unavailable() {
    assert_eq!(parse_search(b"nope", 0), Err(SourceReadError::Unavailable));
    // An error body or wrong shape is a failure, never an empty successful search.
    for body in [&b"{}"[..], br#"{"error":"unavailable"}"#] {
        assert_eq!(parse_search(body, 0), Err(SourceReadError::Unavailable));
    }
}

#[test]
fn huge_trimmed_count_is_one_marker_not_an_allocation_per_result() {
    let p = parse_search(br#"{"memories":[],"trimmed":4294967295}"#, 0).unwrap();
    assert_eq!(p.trimmed_ids, ["unnamed:4294967295"]);
}

#[test]
fn zero_page_budget_reports_truncation_not_an_empty_result() {
    let none = Budget {
        max_pages: 0,
        ..BUDGET
    };
    let r = retrieve(&Fake::ok(), &scope(), "q", NOW, false, none).unwrap();
    assert!(r.hits.is_empty());
    assert_eq!(r.gaps, [RetrievalGap::Truncated]);
}

#[test]
fn structured_fields_are_redacted_or_scrubbed_like_content() {
    const ENV: &[u8] = br#"{"memories":[
      {"memory":{"id":"s","status":"active","sensitive":true,"subject":"ci","predicate":"password","object":"hunter2"}},
      {"memory":{"id":"n","status":"active","subject":"ci","predicate":"token","object":"ghp_abcdefghijklmnop1234"}}]}"#;
    let page = parse_search(ENV, 0).unwrap();
    let mut port = Fake::ok();
    port.pages = vec![Ok(ENV)];
    let r = retrieve(&port, &scope(), "q", NOW, false, BUDGET).unwrap();
    assert_eq!(page.records.len(), 2);
    let by = |id: &str| r.hits.iter().find(|h| h.record.id == id).unwrap();
    let s = &by("s").record;
    assert!(s.subject.is_none() && s.predicate.is_none() && s.object.is_none());
    assert_eq!(by("n").record.object.as_deref(), Some("[redacted]"));
}

#[test]
fn conflicts_use_original_values_before_redaction() {
    const ENV: &[u8] = br#"{"memories":[
      {"memory":{"id":"a","status":"active","subject":"ci","predicate":"token","object":"ghp_aaaaaaaaaaaaaaaaaaaa"}},
      {"memory":{"id":"b","status":"active","subject":"ci","predicate":"token","object":"ghp_bbbbbbbbbbbbbbbbbbbb"}}]}"#;
    let mut port = Fake::ok();
    port.pages = vec![Ok(ENV)];
    let r = retrieve(&port, &scope(), "q", NOW, false, BUDGET).unwrap();
    assert!(r
        .hits
        .iter()
        .all(|h| h.record.state == MemoryState::Conflicting));
    assert!(r
        .hits
        .iter()
        .all(|h| h.record.object.as_deref() == Some("[redacted]")));
}

#[test]
fn a_hostile_returned_count_cannot_overflow_the_offset() {
    let body = br#"{"memories":[],"returned":4294967295,"total_candidates":4294967295}"#;
    let page = parse_search(body, 10).unwrap();
    assert_eq!(page.next_offset, None, "no records means no next page");
}

#[test]
fn unreadable_times_are_reported_not_ignored() {
    let f = Fake::ok();
    let r = retrieve(&f, &scope(), "q", "not-a-time", true, BUDGET).unwrap();
    assert!(r.gaps.contains(&RetrievalGap::UnreadableAsOf));
}
