use portfolio_app::publication::*;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::*;
use portfolio_domain::registry::*;
use portfolio_domain::source::SourceMissingness;
use portfolio_domain::taxonomy::index;
use sha2::{Digest, Sha256};

const T1: &str = "2026-11-10T10:00:00Z";
const T2: &str = "2026-11-11T10:00:00Z";
const T3: &str = "2026-11-12T10:00:00Z";

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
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
fn cands(id: u64, commit: &str, text: &str) -> Vec<Candidate> {
    extract(&ContentFile {
        repository_id: repository_entity_id(id),
        path: "README.md".into(),
        commit: commit.into(),
        blob_id: format!("blob-{commit}"),
        text: text.into(),
    })
    .0
}
struct World {
    records: Vec<SyncRecord>,
    candidates: Vec<Candidate>,
    gaps: Vec<(String, Gap)>,
    complete: bool,
}
fn input<'a>(w: &'a World, recorded_at: &'a str) -> Input<'a> {
    Input {
        registry_id: "reg",
        scope_id: "scope",
        records: &w.records,
        sync_complete: w.complete,
        candidates: &w.candidates,
        gaps: &w.gaps,
        retrieved_at: T1,
        recorded_at,
    }
}
const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n\n## Planned capabilities\n- `sso`: Single sign-on\n";
fn world() -> World {
    let mut candidates = cands(1, "c1", DOC);
    candidates.extend(cands(2, "c1", DOC));
    World {
        records: vec![record(1, "alpha", T1), record(2, "beta", T1)],
        candidates,
        gaps: vec![],
        complete: true,
    }
}
#[test]
fn maps_to_a_valid_registry_with_repository_scoped_capabilities() {
    let w = world();
    let p = map(None, &input(&w, T2)).unwrap();
    assert!(p.changed && p.unmapped.is_empty());
    p.envelope.validate().unwrap();
    let repos: Vec<_> = p
        .envelope
        .entities
        .iter()
        .filter(|e| e.kind == EntityKind::Repository)
        .map(|e| e.label.as_str())
        .collect();
    assert_eq!(repos, ["o/alpha", "o/beta"]);
    // Same documented names in two repositories never share a capability.
    let caps = p
        .envelope
        .entities
        .iter()
        .filter(|e| e.kind == EntityKind::Capability)
        .count();
    assert_eq!(caps, 4);
    let idx = index(p.envelope.entities.iter(), p.envelope.claims.iter());
    let gw = idx
        .iter()
        .find(|e| e.capability.label == "Routes HTTP requests")
        .unwrap();
    assert_eq!(gw.provisions.len(), 1);
    assert_eq!(gw.provisions[0].repositories.len(), 1);
    let planned = idx
        .iter()
        .flat_map(|e| &e.provisions)
        .filter(|p| p.status == portfolio_domain::Status::Planned)
        .count();
    assert_eq!(planned, 2);
    // Raw sync bytes and exact excerpts are retained as evidence.
    assert!(p
        .envelope
        .evidence
        .iter()
        .any(|e| e.raw_content == w.records[0].raw_json));
    assert!(p
        .envelope
        .evidence
        .iter()
        .any(|e| e.raw_content == "- `gw`: Routes HTTP requests"));
}
#[test]
fn replay_is_idempotent_and_order_independent() {
    let w = world();
    let first = map(None, &input(&w, T2)).unwrap();
    let again = map(Some(&first.envelope), &input(&w, T3)).unwrap();
    assert!(!again.changed);
    assert_eq!(again.envelope, first.envelope);
    let mut rev = world();
    rev.records.reverse();
    rev.candidates.reverse();
    let from_scratch = map(None, &input(&rev, T2)).unwrap();
    assert_eq!(
        serde_json::to_vec(&from_scratch.envelope).unwrap(),
        serde_json::to_vec(&first.envelope).unwrap()
    );
}
#[test]
fn changed_content_appends_without_losing_history() {
    let w = world();
    let first = map(None, &input(&w, T2)).unwrap();
    let mut w2 = world();
    w2.candidates = cands(
        1,
        "c2",
        "## Capabilities\n- `gw`: Routes HTTP requests\n- `cache`: Stores results\n",
    );
    let next = map(Some(&first.envelope), &input(&w2, T3)).unwrap();
    assert!(next.changed);
    first.envelope.validate_successor(&next.envelope).unwrap();
    assert!(next.envelope.evidence.len() > first.envelope.evidence.len());
    for old in &first.envelope.claims {
        assert!(next.envelope.claims.iter().any(|c| c == old), "append-only");
    }
    // Backdated recording is refused.
    assert!(map(Some(&first.envelope), &input(&w2, T1)).is_err());
}
#[test]
fn rename_keeps_identity_and_adds_a_version() {
    let w = world();
    let first = map(None, &input(&w, T2)).unwrap();
    let mut w2 = world();
    w2.records.push(record(1, "alpha-renamed", T2));
    let next = map(Some(&first.envelope), &input(&w2, T3)).unwrap();
    first.envelope.validate_successor(&next.envelope).unwrap();
    let e = next
        .envelope
        .entities
        .iter()
        .find(|e| e.id == repository_entity_id(1))
        .unwrap();
    assert_eq!(e.label, "o/alpha-renamed");
    assert_eq!(
        next.envelope
            .evidence
            .iter()
            .filter(|e| e.source.record_id == "1")
            .count(),
        2
    );
}
#[test]
fn unmapped_repository_and_tampered_bytes_are_not_published() {
    let mut w = world();
    w.candidates.extend(cands(9, "c1", DOC));
    let p = map(None, &input(&w, T2)).unwrap();
    assert_eq!(p.unmapped, ["repo-gh-9"]);
    assert!(!p.envelope.entities.iter().any(|e| e.id == "repo-gh-9"));
    let mut bad = world();
    bad.records[0].raw_json = bad.records[0].raw_json.replace("alpha", "alphx");
    assert!(map(None, &input(&bad, T2)).is_err());
}
#[test]
fn incomplete_sync_and_extraction_gaps_stay_explicit() {
    let mut w = world();
    w.complete = false;
    w.gaps = vec![
        (
            "repo-gh-1".into(),
            Gap {
                path: "docs/a.md".into(),
                line: None,
                kind: GapKind::Denied,
            },
        ),
        (
            "repo-gh-1".into(),
            Gap {
                path: "docs/b.md".into(),
                line: None,
                kind: GapKind::Truncated,
            },
        ),
    ];
    let p = map(None, &input(&w, T2)).unwrap();
    let m = &p.envelope.missing;
    assert!(m.iter().any(|m| m.subject.is_none()
        && m.dimension == "repository_inventory"
        && m.reason == SourceMissingness::Unknown));
    assert!(m
        .iter()
        .any(|m| m.dimension.contains("Denied") && m.reason == SourceMissingness::Unauthorized));
    assert!(m
        .iter()
        .any(|m| m.dimension.contains("Truncated") && m.reason == SourceMissingness::Unknown));
    // No claim says anything about repositories absent from history.
    assert_eq!(
        p.envelope
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Repository)
            .count(),
        2
    );
    let again = map(Some(&p.envelope), &input(&w, T3)).unwrap();
    assert!(!again.changed);
}
fn json(w: &World) -> Vec<u8> {
    serde_json::to_vec(&map(None, &input(w, T2)).unwrap().envelope).unwrap()
}
#[test]
fn same_blob_at_two_commits_keeps_both_observations() {
    let mk = |commit: &str| {
        let mut c = cands(1, "x", DOC);
        for c in &mut c {
            c.evidence.commit = commit.into();
            c.evidence.blob_id = "same-blob".into();
        }
        c
    };
    let mut w = world();
    w.candidates = mk("a");
    let first = map(None, &input(&w, T2)).unwrap();
    w.candidates = mk("b");
    let next = map(Some(&first.envelope), &input(&w, T3)).unwrap();
    assert!(next.changed);
    first.envelope.validate_successor(&next.envelope).unwrap();
    let revs = |e: &Envelope| -> Vec<String> {
        e.evidence
            .iter()
            .filter_map(|e| e.source.revision.clone())
            .collect()
    };
    assert!(revs(&next.envelope).contains(&"a".to_string()));
    assert!(revs(&next.envelope).contains(&"b".to_string()));
    let replay = map(Some(&next.envelope), &input(&w, "2026-11-13T10:00:00Z")).unwrap();
    assert!(!replay.changed);
    // Same batch in either order serializes identically.
    let mut both = world();
    both.candidates = mk("a");
    both.candidates.extend(mk("b"));
    let fwd = json(&both);
    both.candidates.reverse();
    assert_eq!(fwd, json(&both));
}
#[test]
fn differing_descriptions_for_one_contract_are_order_independent() {
    let mk = |path: &str, desc: &str| {
        let mut c = cands(1, "c1", &format!("## Capabilities\n- `gw`: {desc}\n"));
        for c in &mut c {
            c.evidence.path = path.into();
            c.contract = "docs-capabilities/1/repo-gh-1/gw".into();
        }
        c
    };
    let mut w = world();
    w.candidates = mk("README.md", "Zeta routes");
    w.candidates.extend(mk("docs/a.md", "Alpha routes"));
    let fwd = json(&w);
    w.candidates.reverse();
    assert_eq!(fwd, json(&w));
    let env = map(None, &input(&w, T2)).unwrap().envelope;
    let caps: Vec<_> = env
        .entities
        .iter()
        .filter(|e| e.kind == EntityKind::Capability)
        .collect();
    assert_eq!(caps.len(), 1);
    assert_eq!(caps[0].label, "Alpha routes");
    // Both assertions stay as evidence.
    for t in ["Zeta routes", "Alpha routes"] {
        assert!(env.evidence.iter().any(|e| e.raw_content.contains(t)));
    }
}
#[test]
fn gap_order_does_not_change_output() {
    let gap = |p: &str, k| {
        (
            "repo-gh-1".to_string(),
            Gap {
                path: p.into(),
                line: None,
                kind: k,
            },
        )
    };
    let mut w = world();
    w.complete = false;
    w.gaps = vec![
        gap("docs/a.md", GapKind::Denied),
        gap("docs/b.md", GapKind::Truncated),
    ];
    let fwd = json(&w);
    w.gaps.reverse();
    assert_eq!(fwd, json(&w));
    // Also on top of a previous envelope.
    let base = map(None, &input(&world(), T2)).unwrap().envelope;
    let a = map(Some(&base), &input(&w, T3)).unwrap().envelope;
    w.gaps.reverse();
    let b = map(Some(&base), &input(&w, T3)).unwrap().envelope;
    assert_eq!(
        serde_json::to_vec(&a).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
}

#[test]
fn wire_bytes_may_differ_from_the_canonical_hash_but_content_may_not() {
    // Real sync rows keep the exact wire bytes; content_sha256 hashes the canonical form.
    let mut w = world();
    let wire = "{ \"name\": \"alpha\",\n \"id\": 1, \"owner\": {\"login\": \"o\"}, \"private\": true, \"archived\": false, \"fork\": false }";
    w.records[0].raw_json = wire.into();
    let p = map(None, &input(&w, T2)).unwrap();
    let ev = p
        .envelope
        .evidence
        .iter()
        .find(|e| e.raw_content == wire)
        .unwrap();
    assert_eq!(
        ev.sha256,
        sha(wire),
        "evidence digest covers the exact bytes"
    );
    p.envelope.validate().unwrap();
    // A changed value is rejected even when the bytes parse.
    w.records[0].raw_json = wire.replace("alpha", "alphx");
    assert!(map(None, &input(&w, T2)).is_err());
}
