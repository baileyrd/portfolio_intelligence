use portfolio_app::agent_query::*;
use portfolio_app::publication::{map, repository_entity_id, Input};
use portfolio_app::registry::*;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, Candidate, ContentFile, Gap};
use portfolio_domain::registry::*;
use sha2::{Digest, Sha256};

const T1: &str = "2026-11-10T10:00:00Z";
const T2: &str = "2026-11-11T10:00:00Z";
const NOW: &str = "2026-11-12T10:00:00Z";
const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n\n## Planned capabilities\n- `sso`: Single sign-on\n";

/// Grant that hides sources by record id fragment (a revoked repository or file).
struct Grant(Vec<&'static str>);
impl RegistryAccess for Grant {
    fn can_read(&self, s: &SourceRef) -> bool {
        !self
            .0
            .iter()
            .any(|h| s.record_id == *h || s.record_id.starts_with(h))
    }
}
fn open() -> Grant {
    Grant(vec![])
}
fn record(id: u64, name: &str, at: &str) -> SyncRecord {
    let raw = format!(
        r#"{{"id":{id},"name":"{name}","owner":{{"login":"o"}},"private":true,"archived":false,"fork":false}}"#
    );
    SyncRecord {
        id,
        content_sha256: format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&serde_json::from_str::<serde_json::Value>(&raw).unwrap())
                    .unwrap()
            )
        ),
        raw_json: raw,
        response_sha256: "r".into(),
        response_url: "https://api.github.com/x".into(),
        retrieved_at: at.into(),
    }
}
fn cands(id: u64, path: &str, text: &str) -> Vec<Candidate> {
    extract(&ContentFile {
        repository_id: repository_entity_id(id),
        path: path.into(),
        commit: "c1".into(),
        blob_id: format!("blob-{id}"),
        text: text.into(),
    })
    .0
}
fn registry(repos: &[u64], gaps: &[(String, Gap)], retrieved: &str) -> RegistryModel {
    build(repos, gaps, retrieved, true)
}
fn build(repos: &[u64], gaps: &[(String, Gap)], retrieved: &str, complete: bool) -> RegistryModel {
    build_with(repos, gaps, retrieved, complete, |_| {})
}
fn build_with(
    repos: &[u64],
    gaps: &[(String, Gap)],
    retrieved: &str,
    complete: bool,
    edit: impl FnOnce(&mut Envelope),
) -> RegistryModel {
    let records: Vec<_> = repos
        .iter()
        .map(|&i| record(i, &format!("r{i}"), T1))
        .collect();
    let candidates: Vec<_> = repos
        .iter()
        .flat_map(|&i| cands(i, &format!("docs/r{i}.md"), DOC))
        .collect();
    let env = map(
        None,
        &Input {
            registry_id: "reg",
            scope_id: "scope",
            records: &records,
            sync_complete: complete,
            candidates: &candidates,
            gaps,
            retrieved_at: retrieved,
            recorded_at: T2,
        },
    )
    .unwrap()
    .envelope;
    let mut env = env;
    edit(&mut env);
    RegistryModel::record_authorized(env, &open(), &NoAuthority).unwrap()
}
fn wire(query: Query, limit: usize, cursor: Option<String>) -> WireRequest {
    WireRequest {
        contract: portfolio_app::agent_query::CONTRACT.into(),
        knowledge: NOW.into(),
        effective: NOW.into(),
        stale_before: T1.into(),
        limit,
        cursor,
        query,
    }
}
fn ask(m: &RegistryModel, a: &Grant, q: Query) -> Response {
    query(m, &wire(q, 100, None), a, &NoAuthority).unwrap()
}
fn text(r: &Response) -> String {
    serde_json::to_string(r).unwrap()
}
fn repo(n: u64) -> Query {
    Query::GetProjectContext {
        project: repository_entity_id(n),
    }
}

#[test]
fn describe_lists_all_nine_queries_as_available_with_limits() {
    let r = ask(&registry(&[1], &[], T1), &open(), Query::Describe);
    assert_eq!(r.items.len(), 9);
    assert!(r
        .items
        .iter()
        .all(|i| i["available"] == true && i["limits"].is_string()));
}

#[test]
fn similar_and_duplicates_are_label_candidates_never_verified() {
    let m = registry(&[1, 2], &[], T1);
    let s = ask(
        &m,
        &open(),
        Query::FindSimilarProjects {
            project: repository_entity_id(1),
        },
    );
    assert_eq!(s.items.len(), 1);
    assert!(s.items[0]["shared_contract_ids"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(!s.items[0]["shared_labels"].as_array().unwrap().is_empty());
    let d = ask(&m, &open(), Query::IdentifyDuplicates);
    assert!(!d.items.is_empty() && d.items.iter().all(|i| i["verified_duplicate"] == false));
    let c = ask(&m, &open(), Query::RecommendConsolidation);
    assert!(c
        .items
        .iter()
        .all(|i| i["decision_required"] == true && i["advisory_only"] == true));
}

#[test]
fn context_relationships_priorities_and_next_actions_are_evidence_only() {
    let m = registry(&[1], &[], T1);
    let ctx = ask(&m, &open(), repo(1));
    assert_eq!(ctx.items.len(), 1);
    assert!(!ctx.items[0]["provisions"].as_array().unwrap().is_empty());
    let rel = ask(
        &m,
        &open(),
        Query::ExplainProjectRelationships {
            project: repository_entity_id(1),
        },
    );
    assert!(
        !rel.items.is_empty()
            && rel
                .items
                .iter()
                .all(|i| !i["evidence_ids"].as_array().unwrap().is_empty())
    );
    // No objective claims exist: empty, not invented.
    assert!(ask(&m, &open(), Query::GetPortfolioPriorities)
        .items
        .is_empty());
    let next = ask(
        &m,
        &open(),
        Query::RecommendNextAction {
            project: repository_entity_id(1),
        },
    );
    let kinds: Vec<_> = next
        .items
        .iter()
        .map(|i| i["kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"fill_gap") && kinds.contains(&"verify_planned"));
    assert!(
        !kinds.contains(&"refresh_stale"),
        "evidence at the cutoff is not stale"
    );
    let mut late = wire(
        Query::RecommendNextAction {
            project: repository_entity_id(1),
        },
        100,
        None,
    );
    late.stale_before = NOW.into();
    let late = query(&m, &late, &open(), &NoAuthority).unwrap();
    assert!(late.items.iter().any(|i| i["kind"] == "refresh_stale"));
}

#[test]
fn empty_missing_and_hidden_projects_answer_identically() {
    let m = registry(&[1, 2], &[], T1);
    let revoked = Grant(vec!["2", "docs/r2.md"]);
    let hidden = ask(&m, &revoked, repo(2));
    let absent = ask(&m, &open(), repo(99));
    assert!(hidden.items.is_empty() && absent.items.is_empty());
    assert_eq!(hidden.availability, "missing_or_unavailable");
    assert_eq!(hidden.availability, absent.availability);
}

#[test]
fn revocation_equals_a_dataset_where_hidden_records_never_existed() {
    let both = registry(&[1, 2], &[], T1);
    let one = registry(&[1], &[], T1);
    let revoked = Grant(vec!["2", "docs/r2.md"]);
    for q in [
        Query::FindExistingCapability { capability: None },
        Query::IdentifyDuplicates,
        Query::RecommendConsolidation,
        Query::FindSimilarProjects {
            project: repository_entity_id(1),
        },
        Query::ExplainProjectRelationships {
            project: repository_entity_id(1),
        },
        Query::RecommendNextAction {
            project: repository_entity_id(1),
        },
        Query::GetPortfolioPriorities,
        Query::Describe,
        repo(1),
    ] {
        let hidden = text(&ask(&both, &revoked, q.clone()));
        assert_eq!(hidden, text(&ask(&one, &open(), q)));
        assert!(!hidden.contains("repo-gh-2") && !hidden.contains("r2.md"));
    }
}

#[test]
fn pages_cover_everything_once_and_bad_cursors_share_one_error() {
    let m = registry(&[1, 2], &[], T1);
    let q = Query::FindExistingCapability { capability: None };
    let all = ask(&m, &open(), q.clone());
    let (mut seen, mut cursor) = (0, None);
    loop {
        let r = query(&m, &wire(q.clone(), 2, cursor), &open(), &NoAuthority).unwrap();
        assert_eq!(
            r.snapshot, all.snapshot,
            "paging never changes the snapshot"
        );
        seen += r.items.len();
        match r.next_cursor {
            Some(c) => cursor = Some(c),
            None => break,
        }
    }
    assert_eq!(seen, all.items.len());
    let first = query(&m, &wire(q.clone(), 2, None), &open(), &NoAuthority).unwrap();
    let c = first.next_cursor.unwrap();
    let other = Query::IdentifyDuplicates;
    for bad in [
        query(&m, &wire(other, 2, Some(c)), &open(), &NoAuthority),
        query(
            &m,
            &wire(q.clone(), 2, Some("x:2".into())),
            &open(),
            &NoAuthority,
        ),
        query(
            &m,
            &wire(q, 2, Some("nocolon".into())),
            &open(),
            &NoAuthority,
        ),
    ] {
        assert_eq!(bad.unwrap_err().to_string(), INVALID_CURSOR);
    }
}

#[test]
fn contract_mismatch_and_bad_limits_are_refused() {
    let m = registry(&[1], &[], T1);
    let mut r = wire(Query::Describe, 10, None);
    r.contract = "portfolio-agent-query-v0".into();
    assert!(query(&m, &r, &open(), &NoAuthority).is_err());
    for limit in [0, 101] {
        assert!(query(
            &m,
            &wire(Query::Describe, limit, None),
            &open(),
            &NoAuthority
        )
        .is_err());
    }
}

#[test]
fn incomplete_sync_marks_the_answer_partial() {
    let full = build(&[1], &[], T1, true);
    let partial = build(&[1], &[], T1, false);
    assert!(!ask(&full, &open(), Query::IdentifyDuplicates).partial);
    assert!(ask(&partial, &open(), Query::IdentifyDuplicates).partial);
}

#[test]
fn tool_calls_map_to_requests_and_refuse_unknown_tools_arguments_and_types() {
    use portfolio_app::agent_query::{tool_request, tool_specs, Defaults};
    use serde_json::json;
    let d = Defaults {
        knowledge: NOW.into(),
        effective: NOW.into(),
        stale_before: T1.into(),
    };
    assert_eq!(tool_specs().len(), 9);
    let ok = tool_request(
        "get_project_context",
        &json!({"project": "p", "limit": 5}),
        &d,
    )
    .unwrap();
    assert_eq!((ok.limit, ok.knowledge.as_str()), (5, NOW));
    for (name, args) in [
        ("delete_project", json!({})),
        ("get_project_context", json!({})),
        ("identify_duplicates", json!({"x": 1})),
        ("identify_duplicates", json!({"limit": "5"})),
        ("identify_duplicates", json!([])),
        ("get_project_context", json!({"project": 3})),
    ] {
        assert!(tool_request(name, &args, &d).is_err(), "{name} {args}");
    }
}

#[test]
fn provisions_keep_applicability_and_selection() {
    let m = registry(&[1], &[], T1);
    let caps = ask(
        &m,
        &open(),
        Query::FindExistingCapability { capability: None },
    );
    let p = &caps.items[0]["provisions"][0];
    assert_eq!(
        (p["applicability"].as_str(), p["selection"].as_str()),
        (Some("uncertain"), Some("candidate"))
    );
    let ctx = ask(&m, &open(), repo(1));
    let p = &ctx.items[0]["provisions"][0]["provision"];
    assert_eq!(
        (p["applicability"].as_str(), p["selection"].as_str()),
        (Some("uncertain"), Some("candidate"))
    );
}

#[test]
fn context_keeps_project_state_claims_and_relationship_selection() {
    let m = build_with(&[1], &[], T1, true, |env| {
        let mut c = env
            .claims
            .iter()
            .find(|c| c.value.entity().is_some())
            .unwrap()
            .clone();
        c.id = "claim-lifecycle".into();
        c.subject = repository_entity_id(1);
        c.predicate = Predicate::Lifecycle;
        c.value = Value::Text("active".into());
        env.claims.push(c);
    });
    let ctx = ask(&m, &open(), repo(1));
    let state = ctx.items[0]["state"].as_array().unwrap();
    assert_eq!(state.len(), 1, "{state:?}");
    assert_eq!(state[0]["predicate"], "lifecycle");
    assert_eq!(state[0]["value"], "active");
    assert!(state[0]["selection"].is_string() && state[0]["applicability"].is_string());
    for e in ctx.items[0]["relationships"].as_array().unwrap() {
        assert!(e["selection"].is_string(), "{e}");
    }
    let next = ask(
        &m,
        &open(),
        Query::RecommendNextAction {
            project: repository_entity_id(1),
        },
    );
    assert!(!text(&next).contains("undeclared:lifecycle"));
}

/// Every query (plus describe), scoped to repository `n` where they take a project.
fn every_query(n: u64) -> Vec<Query> {
    let project = repository_entity_id(n);
    vec![
        Query::Describe,
        Query::FindExistingCapability { capability: None },
        Query::FindSimilarProjects {
            project: project.clone(),
        },
        repo(n),
        Query::IdentifyDuplicates,
        Query::RecommendConsolidation,
        Query::GetPortfolioPriorities,
        Query::ExplainProjectRelationships {
            project: project.clone(),
        },
        Query::RecommendNextAction { project },
        Query::GetActivityCandidates { project: None },
    ]
}

#[test]
fn contract_mismatch_is_refused_for_every_query() {
    let m = registry(&[1], &[], T1);
    for q in every_query(1) {
        let mut r = wire(q.clone(), 10, None);
        r.contract = "portfolio-agent-query-v0".into();
        assert!(query(&m, &r, &open(), &NoAuthority).is_err(), "{q:?}");
    }
}

#[test]
fn every_query_pages_once_and_refuses_foreign_or_malformed_cursors() {
    let m = registry(&[1, 2, 3], &[], T1);
    let queries = every_query(1);
    for q in &queries {
        let all = ask(&m, &open(), q.clone());
        let (mut seen, mut cursor) = (0, None);
        loop {
            let r = query(&m, &wire(q.clone(), 1, cursor), &open(), &NoAuthority).unwrap();
            assert_eq!(r.snapshot, all.snapshot, "{q:?}");
            seen += r.items.len();
            match r.next_cursor {
                Some(c) => cursor = Some(c),
                None => break,
            }
        }
        assert_eq!(seen, all.items.len(), "{q:?}");
        for bad in ["x:1", "nocolon", "x:y"] {
            let err = query(
                &m,
                &wire(q.clone(), 1, Some(bad.into())),
                &open(),
                &NoAuthority,
            );
            assert_eq!(err.unwrap_err().to_string(), INVALID_CURSOR, "{q:?} {bad}");
        }
    }
    // A cursor minted by one query is refused by every other query.
    for (i, a) in queries.iter().enumerate() {
        let Some(c) = query(&m, &wire(a.clone(), 1, None), &open(), &NoAuthority)
            .unwrap()
            .next_cursor
        else {
            continue;
        };
        for (j, b) in queries.iter().enumerate().filter(|(j, _)| *j != i) {
            let err = query(
                &m,
                &wire(b.clone(), 1, Some(c.clone())),
                &open(),
                &NoAuthority,
            );
            assert_eq!(
                err.unwrap_err().to_string(),
                INVALID_CURSOR,
                "{a:?} -> {b:?} ({j})"
            );
        }
    }
}

/// The same query aimed at a project id that never existed.
fn unknown(q: &Query) -> Query {
    let project = repository_entity_id(99);
    match q {
        Query::FindSimilarProjects { .. } => Query::FindSimilarProjects { project },
        Query::ExplainProjectRelationships { .. } => Query::ExplainProjectRelationships { project },
        Query::RecommendNextAction { .. } => Query::RecommendNextAction { project },
        _ => repo(99),
    }
}

#[test]
fn hidden_and_unknown_projects_answer_identically_for_every_project_query() {
    let m = registry(&[1, 2], &[], T1);
    let revoked = Grant(vec!["2", "docs/r2.md"]);
    for q in [
        Query::FindSimilarProjects {
            project: repository_entity_id(2),
        },
        Query::ExplainProjectRelationships {
            project: repository_entity_id(2),
        },
        Query::RecommendNextAction {
            project: repository_entity_id(2),
        },
        repo(2),
    ] {
        let (h, a) = (ask(&m, &revoked, q.clone()), ask(&m, &open(), unknown(&q)));
        assert!(h.items.is_empty(), "{q:?}");
        assert_eq!(h.availability, "missing_or_unavailable");
        assert_eq!(
            (h.availability, h.items.len(), &h.next_cursor),
            (a.availability, a.items.len(), &a.next_cursor)
        );
    }
}

#[test]
fn empty_registry_answers_every_query_without_error() {
    let m = registry(&[], &[], T1);
    for q in every_query(1)
        .into_iter()
        .filter(|q| !matches!(q, Query::Describe))
    {
        let r = ask(&m, &open(), q.clone());
        assert!(r.items.is_empty() && r.next_cursor.is_none(), "{q:?}");
    }
}

// ---- get_activity_candidates (D89) ----

use portfolio_app::activity_derive::{
    derive_snapshot, Config, DerivedDocument, DevelopmentReport, DevelopmentSnapshot, Flag, Label,
    LinkCandidate, RepoInput,
};

fn derived(window_days: u32) -> DerivedDocument {
    let repos: Vec<RepoInput> =
        serde_json::from_str(include_str!("../../../fixtures/activity/repos.json")).unwrap();
    let snapshot = DevelopmentSnapshot::new(
        "binding".into(),
        NOW.into(),
        DevelopmentReport {
            observed: repos,
            unavailable: vec![],
            complete: true,
        },
    );
    let mut doc = derive_snapshot(&snapshot, &[], Config { window_days }, NOW).unwrap();
    doc.derived.links.push(LinkCandidate {
        id: "link-1".into(),
        repo_id: 1,
        project_id: repository_entity_id(2),
        label: Label::UnverifiedNameMatch,
        flags: vec![Flag::Fork],
        evidence: vec![],
    });
    doc
}
fn activity(
    m: &RegistryModel,
    a: &Grant,
    doc: Option<&DerivedDocument>,
    project: Option<u64>,
) -> Response {
    let q = Query::GetActivityCandidates {
        project: project.map(repository_entity_id),
    };
    query_with(m, &wire(q, 100, None), a, &NoAuthority, doc).unwrap()
}
fn kinds(r: &Response) -> Vec<(String, String)> {
    r.items
        .iter()
        .map(|i| {
            (
                i["kind"].as_str().unwrap().into(),
                i["detail"]["repository"].as_str().unwrap().into(),
            )
        })
        .collect()
}

#[test]
fn activity_candidates_are_empty_without_a_derived_document() {
    let r = activity(&registry(&[1], &[], T1), &open(), None, None);
    assert_eq!(
        (r.items.len(), r.availability),
        (0, "missing_or_unavailable")
    );
}

#[test]
fn activity_candidates_are_advisory_labelled_and_never_dormant_for_unknown() {
    let doc = derived(1);
    let r = activity(
        &registry(&[1, 2, 3, 4, 5, 6], &[], T1),
        &open(),
        Some(&doc),
        None,
    );
    assert_eq!(r.availability, "available_or_unknown");
    for i in &r.items {
        assert_eq!(
            (i["advisory"].clone(), i["decision_required"].clone()),
            (true.into(), true.into())
        );
        assert!(matches!(i["basis"].as_str(), Some("observed" | "inferred")));
        assert!(i["detail"]["evidence"]
            .as_array()
            .is_some_and(|e| !e.is_empty()));
    }
    let link = r
        .items
        .iter()
        .find(|i| i["kind"] == "link_candidate")
        .unwrap();
    assert_eq!(
        (
            link["basis"].as_str(),
            link["detail"]["label"].as_str(),
            link["detail"]["verified"].clone()
        ),
        (
            Some("inferred"),
            Some("unverified_name_match"),
            false.into()
        )
    );
    let dormant = r
        .items
        .iter()
        .find(|i| i["kind"] == "dormancy_candidate")
        .unwrap();
    assert!(dormant["detail"]["note"]
        .as_str()
        .unwrap()
        .contains("not abandonment"));
    // A forged dormancy row for a repository whose observation is not complete real work is dropped.
    let mut forged = doc.clone();
    let unknown = forged
        .derived
        .observations
        .iter()
        .find(|o| format!("{:?}", o.kind) == "Unknown")
        .unwrap()
        .repo_id;
    let template = forged.derived.dormancy[0].clone();
    forged
        .derived
        .dormancy
        .push(portfolio_app::activity_derive::DormancyCandidate {
            repo_id: unknown,
            ..template
        });
    let m = registry(&(1..=11).collect::<Vec<_>>(), &[], T1);
    let with = activity(&m, &open(), Some(&forged), None);
    let before = activity(&m, &open(), Some(&doc), None);
    assert_eq!(with.snapshot, before.snapshot);
}

#[test]
fn hidden_entities_vanish_from_activity_candidates_like_a_dataset_without_them() {
    let doc = derived(1);
    let hide2 = Grant(vec!["2", "docs/r2.md"]);
    let with_hidden = activity(&registry(&[1, 2, 3], &[], T1), &hide2, Some(&doc), None);
    assert!(kinds(&with_hidden)
        .iter()
        .all(|(_, repo)| repo != &repository_entity_id(2)));
    // The link names repo 2 as its project, so it goes too.
    assert!(!text(&with_hidden).contains(&repository_entity_id(2)));
    assert!(with_hidden
        .items
        .iter()
        .all(|i| i["kind"] != "link_candidate"));
    let never_existed = activity(&registry(&[1, 3], &[], T1), &open(), Some(&doc), None);
    assert_eq!(with_hidden.snapshot, never_existed.snapshot);
}

#[test]
fn activity_candidates_can_be_scoped_to_a_project_and_unknown_projects_answer_as_hidden() {
    let doc = derived(1);
    let m = registry(&[1, 2, 3], &[], T1);
    let one = activity(&m, &open(), Some(&doc), Some(1));
    assert!(!one.items.is_empty());
    assert!(kinds(&one)
        .iter()
        .all(|(_, r)| r == &repository_entity_id(1)));
    let hidden = activity(&m, &Grant(vec!["2", "docs/r2.md"]), Some(&doc), Some(2));
    let unknown = activity(&m, &open(), Some(&doc), Some(99));
    assert_eq!(
        (hidden.items.len(), hidden.availability),
        (0, "missing_or_unavailable")
    );
    assert_eq!(text(&hidden), text(&unknown));
}

#[test]
fn v1_requests_and_foreign_derived_documents_are_refused() {
    let m = registry(&[1], &[], T1);
    let mut old = wire(Query::Describe, 10, None);
    old.contract = "portfolio-agent-query-v1".into();
    assert!(query(&m, &old, &open(), &NoAuthority).is_err());
    let mut doc = derived(1);
    doc.contract = "portfolio-development-derived-v2".into();
    let q = wire(Query::GetActivityCandidates { project: None }, 10, None);
    assert!(query_with(&m, &q, &open(), &NoAuthority, Some(&doc)).is_err());
}

/// A document derived separately from a source holding only `ids`, with `unavailable` repositories
/// requested but unread (so the run is incomplete when any are named).
fn derived_over(ids: &[u64], unavailable: &[u64]) -> DerivedDocument {
    let repos: Vec<RepoInput> =
        serde_json::from_str(include_str!("../../../fixtures/activity/repos.json")).unwrap();
    let snapshot = DevelopmentSnapshot::new(
        "binding".into(),
        NOW.into(),
        DevelopmentReport {
            observed: repos.into_iter().filter(|r| ids.contains(&r.id)).collect(),
            unavailable: unavailable.to_vec(),
            complete: unavailable.is_empty(),
        },
    );
    let mut doc = derive_snapshot(&snapshot, &[], Config { window_days: 1 }, NOW).unwrap();
    doc.derived.links.push(LinkCandidate {
        id: "link-1".into(),
        repo_id: 1,
        project_id: repository_entity_id(3),
        label: Label::UnverifiedNameMatch,
        flags: vec![],
        evidence: vec![],
    });
    doc
}

#[test]
fn activity_candidates_reveal_nothing_about_a_hidden_repository_in_the_source() {
    // Source A also holds hidden repository 2 and lists hidden 9 as unread (an incomplete run);
    // source B never saw them. Same visible evidence, so the answers must be byte-identical:
    // no whole-source digest, no whole-source completeness.
    let with_hidden = derived_over(&[1, 2, 3], &[9]);
    let without = derived_over(&[1, 3], &[]);
    assert_ne!(with_hidden.snapshot_sha256, without.snapshot_sha256);
    assert!(!with_hidden.complete && without.complete);
    let hidden = Grant(vec!["2", "docs/r2.md", "9", "docs/r9.md"]);
    let a = activity(
        &registry(&[1, 2, 3, 9], &[], T1),
        &hidden,
        Some(&with_hidden),
        None,
    );
    let b = activity(&registry(&[1, 3], &[], T1), &open(), Some(&without), None);
    assert!(!a.items.is_empty());
    assert_eq!(text(&a), text(&b));
    assert!(!text(&a).contains(&with_hidden.snapshot_sha256));
    // A visible unread repository is reported: completeness is scoped to the visible view.
    let visible_gap = derived_over(&[1, 3], &[3]);
    let r = activity(
        &registry(&[1, 3], &[], T1),
        &open(),
        Some(&visible_gap),
        None,
    );
    assert!(r.items.iter().all(|i| i["snapshot_complete"] == false));
}

fn link(id: &str, repo: u64, project: u64, flags: Vec<Flag>) -> LinkCandidate {
    LinkCandidate {
        id: id.into(),
        repo_id: repo,
        project_id: repository_entity_id(project),
        label: Label::UnverifiedNameMatch,
        flags,
        evidence: vec![],
    }
}
fn with_links(ids: &[u64], links: Vec<LinkCandidate>) -> DerivedDocument {
    let mut doc = derived_over(ids, &[]);
    doc.derived.links = links;
    doc
}

#[test]
fn link_ambiguity_flags_are_recomputed_from_the_authorized_links() {
    use Flag::{Fork, MultipleRepositories, SharedRepository};
    // Hidden repository 2 also matches visible project 3: whole-source derive marks the visible
    // link `multiple_repositories`; without repository 2 it has no such flag. Same answer needed.
    let with_hidden = with_links(
        &[1, 2, 3],
        vec![
            link("l1", 1, 3, vec![Fork, MultipleRepositories]),
            link("l2", 2, 3, vec![MultipleRepositories]),
        ],
    );
    let without = with_links(&[1, 3], vec![link("l1", 1, 3, vec![Fork])]);
    let hidden = Grant(vec!["2", "docs/r2.md"]);
    let a = activity(
        &registry(&[1, 2, 3], &[], T1),
        &hidden,
        Some(&with_hidden),
        None,
    );
    let b = activity(&registry(&[1, 3], &[], T1), &open(), Some(&without), None);
    assert!(a.items.iter().any(|i| i["kind"] == "link_candidate"));
    assert_eq!(text(&a), text(&b));
    // Hidden project 4 also matches visible repository 1: `shared_repository` is dropped too.
    let with_hidden = with_links(
        &[1, 3, 4],
        vec![
            link("l1", 1, 3, vec![SharedRepository]),
            link("l2", 1, 4, vec![SharedRepository]),
        ],
    );
    let without = with_links(&[1, 3], vec![link("l1", 1, 3, vec![])]);
    let hide4 = Grant(vec!["4", "docs/r4.md"]);
    let a = activity(
        &registry(&[1, 3, 4], &[], T1),
        &hide4,
        Some(&with_hidden),
        None,
    );
    let b = activity(&registry(&[1, 3], &[], T1), &open(), Some(&without), None);
    assert_eq!(text(&a), text(&b));
    // When both sides are visible the aggregate flags are real, whatever the file said.
    let both = with_links(
        &[1, 2, 3],
        vec![link("l1", 1, 3, vec![]), link("l2", 2, 3, vec![])],
    );
    let r = activity(&registry(&[1, 2, 3], &[], T1), &open(), Some(&both), None);
    let flags: Vec<_> = r
        .items
        .iter()
        .filter(|i| i["kind"] == "link_candidate")
        .map(|i| i["detail"]["flags"].clone())
        .collect();
    assert_eq!(flags, vec![serde_json::json!(["multiple_repositories"]); 2]);
}
