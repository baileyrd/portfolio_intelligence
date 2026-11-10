use portfolio_adapters::{read_fixture, registry::RegistrySqliteStore, SqliteStore};
use portfolio_app::{
    registry::*, registry_store::RegistryStore, registry_transition::*, PortfolioStore,
};
use portfolio_domain::{
    registry::*,
    source::{SourceKind, SourceMissingness},
    Portfolio,
};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
const T1: &str = "2026-11-01T12:00:00Z";
const T2: &str = "2026-11-02T12:00:00Z";
const T9: &str = "2026-11-30T12:00:00Z";
fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "projections-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn db(&self) -> PathBuf {
        self.0.join("registry.sqlite")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
struct Access(bool);
impl RegistryAccess for Access {
    fn can_read(&self, s: &SourceRef) -> bool {
        self.0 && s.scope_id == "test-grant"
    }
}
// Test-only exact-record authorization, never a production verifier.
struct Authority(Envelope);
impl DecisionAuthority for Authority {
    fn verify(&self, registry: &str, d: &Decision, e: &[&Evidence]) -> bool {
        registry == self.0.registry_id
            && self.0.decisions.contains(d)
            && e.len() == d.authorization_evidence_ids.len()
            && e.iter().all(|v| self.0.evidence.contains(v))
    }
}
fn sample() -> Envelope {
    let mut e: Envelope =
        serde_json::from_slice(include_bytes!("../../../contracts/v2/example.json")).unwrap();
    e.illustrative = false;
    for v in &mut e.evidence {
        v.source.scope_id = "test-grant".into();
    }
    e
}
fn bytes(e: &Envelope) -> Vec<u8> {
    serde_json::to_vec_pretty(e).unwrap()
}
fn successor(e: &Envelope) -> Envelope {
    let mut n = e.clone();
    let mut c = n.claims[2].clone();
    c.id = "later-life".into();
    c.value = Value::Text("dormant".into());
    c.recorded_at = T2.into();
    c.supersedes = vec![n.claims[2].id.clone()];
    n.claims.push(c);
    n
}
fn count(c: &Connection, table: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}
fn projection(c: &Connection) -> Vec<String> {
    let mut out = vec![];
    for table in [
        "registry_entities",
        "registry_evidence",
        "registry_claims",
        "registry_decisions",
        "registry_conflicts",
        "registry_links",
        "registry_missing",
    ] {
        let mut stmt = c
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1,2,3,4"))
            .unwrap();
        let n = stmt.column_count();
        let rows = stmt
            .query_map([], |r| {
                let mut line = table.to_string();
                for i in 0..n {
                    line.push_str(&format!("|{:?}", r.get_ref(i)?));
                }
                Ok(line)
            })
            .unwrap();
        out.extend(rows.map(|v| v.unwrap()));
    }
    out
}
#[test]
fn exact_snapshots_relational_edges_and_deterministic_rebuild_survive_restart() {
    let t = Temp::new();
    let e = sample();
    let raw = bytes(&e);
    let next = successor(&e);
    let second = bytes(&next);
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    assert!(s.publish(&raw, &Access(true), &NoAuthority).unwrap());
    assert!(s.publish(&second, &Access(true), &NoAuthority).unwrap());
    assert!(!s.publish(&raw, &Access(true), &NoAuthority).unwrap());
    let c = Connection::open(t.db()).unwrap();
    let before = projection(&c);
    assert_eq!(count(&c, "registry_snapshots"), 2);
    assert_eq!(count(&c, "registry_entities"), 6);
    assert_eq!(count(&c, "registry_claims"), 9);
    assert_eq!(count(&c, "registry_links"), 10);
    assert_eq!(
        c.query_row(
            "SELECT payload FROM registry_snapshots WHERE id=1",
            [],
            |r| r.get::<_, Vec<u8>>(0)
        )
        .unwrap(),
        raw
    );
    let indexes:i64=c.query_row("SELECT count(*) FROM sqlite_master WHERE type='index' AND name IN ('claims_by_subject','claims_by_target','evidence_by_source','links_by_target','decisions_by_context')",[],|r|r.get(0)).unwrap();
    assert_eq!(indexes, 5);
    s.rebuild(&Access(true), &NoAuthority).unwrap();
    assert_eq!(projection(&c), before);
    drop(s);
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    s.rebuild(&Access(true), &NoAuthority).unwrap();
    assert_eq!(projection(&c), before);
    let current = s
        .restore(&e.registry_id, None, &Access(true), &NoAuthority)
        .unwrap();
    assert_eq!(
        current
            .view(T9, T2, &Access(true), &NoAuthority)
            .unwrap()
            .claims
            .len(),
        5
    );
    let previous = s
        .restore(
            &e.registry_id,
            Some(&sha(&raw)),
            &Access(true),
            &NoAuthority,
        )
        .unwrap();
    assert_eq!(
        previous
            .view(T9, T2, &Access(true), &NoAuthority)
            .unwrap()
            .claims
            .len(),
        4
    );
    let mut unpublished = e.clone();
    unpublished.registry_id = "unpublished".into();
    assert!(RegistrySqliteStore::open_read_only(&t.db())
        .unwrap()
        .publish(&bytes(&unpublished), &Access(true), &NoAuthority)
        .is_err());
}
#[test]
fn publication_and_rebuild_failures_roll_back_every_table() {
    let t = Temp::new();
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    let e = sample();
    s.publish(&bytes(&e), &Access(true), &NoAuthority).unwrap();
    let c = Connection::open(t.db()).unwrap();
    let before = projection(&c);
    c.execute_batch("CREATE TRIGGER fail_claim BEFORE INSERT ON registry_claims BEGIN SELECT RAISE(ABORT,'injected projection failure'); END;").unwrap();
    assert!(s
        .publish(&bytes(&successor(&e)), &Access(true), &NoAuthority)
        .is_err());
    assert_eq!(count(&c, "registry_snapshots"), 1);
    assert_eq!(projection(&c), before);
    assert!(s.rebuild(&Access(true), &NoAuthority).is_err());
    assert_eq!(projection(&c), before);
    c.execute_batch("DROP TRIGGER fail_claim").unwrap();
    drop(s);
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    s.rebuild(&Access(true), &NoAuthority).unwrap();
    assert_eq!(projection(&c), before);
}
#[test]
fn interrupted_writer_preserves_published_destination() {
    let t = Temp::new();
    let e = sample();
    let raw = bytes(&e);
    {
        let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
        s.publish(&raw, &Access(true), &NoAuthority).unwrap();
    }
    {
        let mut c = Connection::open(t.db()).unwrap();
        let tx = c.transaction().unwrap();
        tx.execute("INSERT INTO registry_snapshots(registry_id,digest,payload,parent_id) VALUES('unfinished','bad',x'00',1)",[]).unwrap();
        tx.execute("DELETE FROM registry_claims", []).unwrap();
    }
    let s = RegistrySqliteStore::open(&t.db()).unwrap();
    assert!(s
        .restore(&e.registry_id, None, &Access(true), &NoAuthority)
        .is_ok());
    assert_eq!(
        count(&Connection::open(t.db()).unwrap(), "registry_claims"),
        4
    );
}
#[test]
fn revoked_access_never_becomes_durable_permission_even_for_cached_models() {
    let t = Temp::new();
    let e = sample();
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    s.publish(&bytes(&e), &Access(true), &NoAuthority).unwrap();
    let cached = s
        .restore(&e.registry_id, None, &Access(true), &NoAuthority)
        .unwrap();
    assert!(cached
        .view(T9, T1, &Access(false), &NoAuthority)
        .unwrap()
        .claims
        .is_empty());
    assert!(s
        .restore(&e.registry_id, None, &Access(false), &NoAuthority)
        .is_err());
    assert!(s.publish(&bytes(&e), &Access(false), &NoAuthority).is_err());
    assert!(s.rebuild(&Access(false), &NoAuthority).is_err());
    assert!(s
        .restore(&e.registry_id, None, &Access(true), &NoAuthority)
        .is_ok());
    let mut forged = e;
    for v in &mut forged.evidence {
        v.source.scope_id = "payload-is-not-a-grant".into();
    }
    assert!(s
        .publish(&bytes(&forged), &Access(true), &NoAuthority)
        .is_err());
}
#[test]
fn rejects_mutation_backdating_and_future_wire_contract() {
    let t = Temp::new();
    let e = sample();
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    s.publish(&bytes(&e), &Access(true), &NoAuthority).unwrap();
    for mode in 0..4 {
        let mut bad = successor(&e);
        match mode {
            0 => bad.claims[0].analyzer = "changed".into(),
            1 => bad.claims.last_mut().unwrap().recorded_at = T1.into(),
            2 => bad.contract = "future".into(),
            _ => bad.entities[0].kind = EntityKind::Capability,
        };
        assert!(s
            .publish(&bytes(&bad), &Access(true), &NoAuthority)
            .is_err());
    }
    assert_eq!(
        count(&Connection::open(t.db()).unwrap(), "registry_snapshots"),
        1
    );
}
#[test]
fn corruption_collision_and_broken_lineage_fail_closed() {
    for mode in 0..4 {
        let t = Temp::new();
        let e = sample();
        let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
        s.publish(&bytes(&e), &Access(true), &NoAuthority).unwrap();
        let second = bytes(&successor(&e));
        s.publish(&second, &Access(true), &NoAuthority).unwrap();
        let c = Connection::open(t.db()).unwrap();
        match mode {
            0 => {
                c.execute("UPDATE registry_snapshots SET payload=x'00' WHERE id=1", [])
                    .unwrap();
            }
            1 => {
                c.execute(
                    "UPDATE registry_snapshots SET digest=?1 WHERE id=1",
                    [sha(b"collision")],
                )
                .unwrap();
            }
            2 => {
                c.execute(
                    "UPDATE registry_snapshots SET parent_id=NULL WHERE id=2",
                    [],
                )
                .unwrap();
            }
            _ => {
                c.execute(
                    "UPDATE registry_snapshots SET registry_id='forged' WHERE id=1",
                    [],
                )
                .unwrap();
            }
        };
        let before = projection(&c);
        assert!(s
            .restore(&e.registry_id, None, &Access(true), &NoAuthority)
            .is_err());
        assert!(s.rebuild(&Access(true), &NoAuthority).is_err());
        assert!(s.publish(&second, &Access(true), &NoAuthority).is_err());
        assert_eq!(projection(&c), before);
    }
}
#[test]
fn future_and_v1_databases_are_rejected_without_changing_bytes() {
    for version in [1, 3] {
        let t = Temp::new();
        {
            let c = Connection::open(t.db()).unwrap();
            c.execute_batch(&format!("CREATE TABLE preserve(value TEXT); INSERT INTO preserve VALUES('prior'); PRAGMA user_version={version};")).unwrap();
        }
        let before = std::fs::read(t.db()).unwrap();
        assert!(RegistrySqliteStore::open(&t.db()).is_err());
        assert!(RegistrySqliteStore::open_read_only(&t.db()).is_err());
        assert_eq!(std::fs::read(t.db()).unwrap(), before);
        assert!(!t.0.join("registry.sqlite-wal").exists());
    }
}
#[test]
fn schema_upgrade_is_atomic_rebuilds_and_records_checksums() {
    let t = Temp::new();
    let e = sample();
    let raw = bytes(&e);
    {
        let c = Connection::open(t.db()).unwrap();
        c.execute_batch(include_str!("../src/migrations/registry-1.sql"))
            .unwrap();
        c.execute(
            "INSERT INTO migration_history VALUES(1,?1)",
            [sha(include_bytes!("../src/migrations/registry-1.sql"))],
        )
        .unwrap();
        c.execute_batch("PRAGMA application_id=1346982450; PRAGMA user_version=1;")
            .unwrap();
        c.execute(
            "INSERT INTO registry_snapshots(registry_id,digest,payload) VALUES(?1,?2,?3)",
            params![e.registry_id, sha(&raw), raw],
        )
        .unwrap();
    }
    let s = RegistrySqliteStore::open(&t.db()).unwrap();
    assert!(s
        .restore(&e.registry_id, None, &Access(true), &NoAuthority)
        .is_ok());
    let c = Connection::open(t.db()).unwrap();
    assert_eq!(count(&c, "migration_history"), 2);
    assert_eq!(count(&c, "registry_claims"), 4);
    c.execute(
        "UPDATE migration_history SET digest='forged' WHERE version=1",
        [],
    )
    .unwrap();
    drop(s);
    assert!(RegistrySqliteStore::open(&t.db()).is_err());
    // A malformed old snapshot aborts the migration and leaves its old schema/history readable.
    let b = Temp::new();
    {
        let c = Connection::open(b.db()).unwrap();
        c.execute_batch(include_str!("../src/migrations/registry-1.sql"))
            .unwrap();
        c.execute(
            "INSERT INTO migration_history VALUES(1,?1)",
            [sha(include_bytes!("../src/migrations/registry-1.sql"))],
        )
        .unwrap();
        c.execute_batch("PRAGMA application_id=1346982450; PRAGMA user_version=1; INSERT INTO registry_snapshots(registry_id,digest,payload) VALUES('r','bad',x'00');").unwrap();
    }
    let before = std::fs::read(b.db()).unwrap();
    assert!(RegistrySqliteStore::open(&b.db()).is_err());
    assert_eq!(std::fs::read(b.db()).unwrap(), before);
}
fn decision_sample() -> Envelope {
    let v: serde_json::Value = serde_json::from_str(include_str!(
        "../../../contracts/v1/examples/identity-evidence.json"
    ))
    .unwrap();
    let mut value = v["decision"].clone();
    value["contract"] = CONTRACT.into();
    let mut e: Envelope = serde_json::from_value(value).unwrap();
    e.illustrative = false;
    for d in &mut e.decisions {
        d.illustrative = false;
        d.authorized_by.scope_id = "test-grant".into();
    }
    for v in &mut e.evidence {
        v.source.scope_id = "test-grant".into();
    }
    e
}
#[test]
fn decision_and_conflict_revisions_round_trip_without_resolving_uncertainty() {
    let t = Temp::new();
    let e = decision_sample();
    let authority = Authority(e.clone());
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    assert!(s.publish(&bytes(&e), &Access(true), &NoAuthority).is_err());
    s.publish(&bytes(&e), &Access(true), &authority).unwrap();
    let mut next = e.clone();
    let mut conflict = next.conflicts.last().unwrap().clone();
    conflict.id = "reopened".into();
    conflict.supersedes = vec![next.conflicts.last().unwrap().id.clone()];
    conflict.resolution_decision_id = None;
    conflict.recorded_at = "2026-11-20T12:00:00Z".into();
    next.conflicts.push(conflict);
    let a = Authority(next.clone());
    s.publish(&bytes(&next), &Access(true), &a).unwrap();
    s.rebuild(&Access(true), &a).unwrap();
    drop(s);
    let s = RegistrySqliteStore::open_read_only(&t.db()).unwrap();
    let model = s.restore(&e.registry_id, None, &Access(true), &a).unwrap();
    let actual = model.view(T9, T2, &Access(true), &a).unwrap();
    let expected = RegistryModel::record_authorized(next.clone(), &Access(true), &a).unwrap();
    let expected = expected.view(T9, T2, &Access(true), &a).unwrap();
    assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
    assert_eq!(actual.conflicts.len(), next.conflicts.len());
    assert!(actual
        .conflicts
        .iter()
        .any(|v| v.state == ConflictState::Uncertain));
    assert!(s
        .restore(&e.registry_id, None, &Access(true), &NoAuthority)
        .is_err());
    assert!(model
        .view(T9, T2, &Access(true), &NoAuthority)
        .unwrap()
        .decisions
        .is_empty());
    let c = Connection::open(t.db()).unwrap();
    assert_eq!(
        count(&c, "registry_decisions"),
        e.decisions.len() as i64 * 2
    );
    assert_eq!(
        count(&c, "registry_conflicts"),
        (e.conflicts.len() * 2 + 1) as i64
    );
}
fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/portfolio-v1.json")
}
fn transition() -> (V1Transition, Envelope) {
    let raw = std::fs::read(fixture()).unwrap();
    let old: Portfolio = serde_json::from_slice(&raw).unwrap();
    let hash = sha(&raw);
    let mappings = old
        .projects
        .iter()
        .map(|e| (EntityKind::Project, e.id.as_str(), e.name.as_str()))
        .chain(
            old.repositories
                .iter()
                .map(|e| (EntityKind::Repository, e.id.as_str(), e.full_name.as_str())),
        )
        .enumerate()
        .map(|(i, (kind, id, _))| IdentityMapping {
            snapshot_sha256: hash.clone(),
            kind,
            old_id: id.into(),
            new_id: format!("explicit-{i}"),
        })
        .collect::<Vec<_>>();
    let mut e = Envelope {
        contract: CONTRACT.into(),
        illustrative: false,
        registry_id: "migration-test".into(),
        entities: vec![],
        evidence: vec![],
        claims: vec![],
        decisions: vec![],
        conflicts: vec![],
        missing: vec![],
    };
    for m in &mappings {
        e.entities.push(Entity {
            id: m.new_id.clone(),
            kind: m.kind,
            label: format!("Explicit candidate {}", m.old_id),
        });
        e.missing.push(Missing {
            subject: Some(m.new_id.clone()),
            dimension: "v1 assertions not converted".into(),
            reason: SourceMissingness::Unsupported,
        });
    }
    for v in old.evidence {
        e.evidence.push(Evidence {
            id: format!("mapped-{}", v.id),
            source: SourceRef {
                source: SourceKind::GitHub,
                scope_id: "test-grant".into(),
                record_id: format!("{}:{}", v.repository_id, v.path),
                revision: Some(v.revision),
                locator: Some(v.url),
            },
            retrieved_at: v.retrieved_at,
            recorded_at: "2026-11-10T00:00:00Z".into(),
            source_time: None,
            sha256: sha(v.content.as_bytes()),
            raw_content: v.content,
        });
    }
    (
        V1Transition::prepare(&raw, &e.registry_id, mappings).unwrap(),
        e,
    )
}
#[test]
fn explicit_transition_preserves_originals_artifacts_and_crosswalk_on_restart_and_replay() {
    let t = Temp::new();
    let (tr, e) = transition();
    let raw = bytes(&e);
    let old = read_fixture(&fixture()).unwrap();
    let source = t.0.join("source.sqlite");
    {
        let mut s = SqliteStore::open(&source).unwrap();
        s.ingest(&old).unwrap();
    }
    let before = std::fs::read(&source).unwrap();
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    assert!(s
        .publish_v1_transition(&tr, &fixture(), &raw, &Access(true), &NoAuthority)
        .unwrap());
    drop(s);
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    assert!(!s
        .publish_v1_transition(&tr, &fixture(), &raw, &Access(true), &NoAuthority)
        .unwrap());
    s.rebuild(&Access(true), &NoAuthority).unwrap();
    let c = Connection::open(t.db()).unwrap();
    assert_eq!(count(&c, "identity_crosswalk"), 8);
    assert_eq!(count(&c, "legacy_artifacts"), 10);
    assert_eq!(
        c.query_row("SELECT payload FROM legacy_inputs", [], |r| r
            .get::<_, Vec<u8>>(0))
            .unwrap(),
        tr.original_bytes()
    );
    for v in &old.evidence {
        let stored: Vec<u8> = c
            .query_row(
                "SELECT payload FROM legacy_artifacts WHERE evidence_id=?1",
                [&v.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            stored,
            std::fs::read(fixture().parent().unwrap().join(&v.artifact)).unwrap()
        );
    }
    assert_eq!(std::fs::read(&source).unwrap(), before);
    assert_eq!(
        SqliteStore::open_read_only(&source)
            .unwrap()
            .load()
            .unwrap()
            .evidence
            .len(),
        10
    );
    assert!(s
        .restore(&e.registry_id, None, &Access(false), &NoAuthority)
        .is_err());
}
#[test]
fn transition_failure_collision_and_access_loss_preserve_source_and_destination() {
    let t = Temp::new();
    let (tr, e) = transition();
    let original = std::fs::read(fixture()).unwrap();
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    let c = Connection::open(t.db()).unwrap();
    c.execute_batch("CREATE TRIGGER fail_artifact BEFORE INSERT ON legacy_artifacts BEGIN SELECT RAISE(ABORT,'interrupted migration'); END;").unwrap();
    assert!(s
        .publish_v1_transition(&tr, &fixture(), &bytes(&e), &Access(true), &NoAuthority)
        .is_err());
    for table in [
        "registry_snapshots",
        "registry_entities",
        "legacy_inputs",
        "identity_crosswalk",
        "legacy_artifacts",
    ] {
        assert_eq!(count(&c, table), 0);
    }
    c.execute_batch("DROP TRIGGER fail_artifact").unwrap();
    assert!(s
        .publish_v1_transition(&tr, &fixture(), &bytes(&e), &Access(false), &NoAuthority)
        .is_err());
    for mode in 0..3 {
        let mut bad = e.clone();
        match mode {
            0 => bad.entities[0].id = "absent".into(),
            1 => bad.missing.clear(),
            _ => bad.evidence[0].source.record_id = "wrong identity".into(),
        };
        assert!(s
            .publish_v1_transition(&tr, &fixture(), &bytes(&bad), &Access(true), &NoAuthority)
            .is_err());
    }
    s.publish_v1_transition(&tr, &fixture(), &bytes(&e), &Access(true), &NoAuthority)
        .unwrap();
    let before = projection(&c);
    let mut changed = original.clone();
    changed.push(b' ');
    let tr2 = V1Transition::prepare(
        &changed,
        &e.registry_id,
        tr.mappings()
            .iter()
            .cloned()
            .map(|mut m| {
                m.snapshot_sha256 = sha(&changed);
                m
            })
            .collect(),
    )
    .unwrap();
    assert!(s
        .publish_v1_transition(&tr2, &fixture(), &bytes(&e), &Access(true), &NoAuthority)
        .is_err());
    let staged = t.0.join("staged");
    std::fs::create_dir(&staged).unwrap();
    for v in &read_fixture(&fixture()).unwrap().evidence {
        let target = staged.join(&v.artifact);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(fixture().parent().unwrap().join(&v.artifact), target).unwrap();
    }
    let staged_fixture = staged.join("snapshot.json");
    std::fs::write(&staged_fixture, &changed).unwrap();
    // Both inputs are valid, but reusing a target identity from another digest is
    // refused; this API has no implicit cross-snapshot continuity authority.
    assert!(s
        .publish_v1_transition(
            &tr2,
            &staged_fixture,
            &bytes(&e),
            &Access(true),
            &NoAuthority
        )
        .is_err());
    assert_eq!(count(&c, "legacy_inputs"), 1);
    assert_eq!(projection(&c), before);
    assert_eq!(std::fs::read(fixture()).unwrap(), original);
    c.execute(
        "UPDATE identity_crosswalk SET old_id='forged' WHERE old_id='ledger'",
        [],
    )
    .unwrap();
    assert!(s.rebuild(&Access(true), &NoAuthority).is_err());
    assert_eq!(projection(&c), before);
}
#[test]
fn preserved_artifact_corruption_stops_rebuild_without_touching_projections() {
    let t = Temp::new();
    let (tr, e) = transition();
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    s.publish_v1_transition(&tr, &fixture(), &bytes(&e), &Access(true), &NoAuthority)
        .unwrap();
    let c = Connection::open(t.db()).unwrap();
    let before = projection(&c);
    c.execute(
        "UPDATE legacy_artifacts SET payload=x'00' WHERE evidence_id='ledger-0'",
        [],
    )
    .unwrap();
    assert!(s.rebuild(&Access(true), &NoAuthority).is_err());
    assert_eq!(projection(&c), before);
}

#[test]
fn shared_repository_and_all_entity_kinds_project_without_name_merging() {
    let v: serde_json::Value = serde_json::from_str(include_str!(
        "../../../contracts/v1/examples/identity-evidence.json"
    ))
    .unwrap();
    let mut shared = v["shared"].clone();
    shared["contract"] = CONTRACT.into();
    let mut e: Envelope = serde_json::from_value(shared).unwrap();
    e.illustrative = false;
    for v in &mut e.evidence {
        v.source.scope_id = "test-grant".into();
    }
    for v in &mut e.claims {
        if let Value::Ownership(v) = &mut v.value {
            v.principal.scope_id = "test-grant".into();
        }
    }
    let extra = sample();
    e.entities.extend(extra.entities);
    e.evidence.extend(extra.evidence);
    e.claims.extend(extra.claims);
    e.missing.extend(extra.missing);
    // Same labels are not the same ID. Storage must retain both declarations.
    e.entities[0].label = "Repeated label".into();
    e.entities[1].label = "Repeated label".into();
    let t = Temp::new();
    let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
    s.publish(&bytes(&e), &Access(true), &NoAuthority).unwrap();
    let c = Connection::open(t.db()).unwrap();
    let kinds: i64 = c
        .query_row(
            "SELECT count(DISTINCT kind) FROM registry_entities",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(kinds, 7);
    assert_eq!(
        c.query_row(
            "SELECT count(*) FROM registry_entities WHERE label='Repeated label'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        2
    );
    let before = projection(&c);
    c.execute("UPDATE registry_claims SET target=NULL", [])
        .unwrap();
    s.rebuild(&Access(true), &NoAuthority).unwrap();
    assert_eq!(projection(&c), before);
    let m = s
        .restore(&e.registry_id, None, &Access(true), &NoAuthority)
        .unwrap();
    let actual = m.view(T9, T2, &Access(true), &NoAuthority).unwrap();
    assert_eq!(
        actual
            .evidence
            .iter()
            .map(|v| v.retrieved_at.as_str())
            .collect::<Vec<_>>(),
        e.evidence
            .iter()
            .map(|v| v.retrieved_at.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn read_only_query_snapshot_reuses_lineage_integrity_checks() {
    let temp = Temp::new();
    let e = sample();
    RegistrySqliteStore::open(&temp.db())
        .unwrap()
        .publish(&bytes(&e), &Access(true), &NoAuthority)
        .unwrap();
    let c = Connection::open(temp.db()).unwrap();
    c.execute("UPDATE registry_snapshots SET payload=x'7b7d'", [])
        .unwrap();
    assert!(RegistrySqliteStore::open_read_only(&temp.db())
        .unwrap()
        .query_snapshot(&e.registry_id)
        .is_err());
}

#[test]
fn m1_acceptance_clean_and_upgraded_stores_have_identical_paginated_provenance_after_restart() {
    use portfolio_app::registry_query::{Direction, Query, Request};
    let clean = Temp::new();
    let upgrade = Temp::new();
    let e = sample();
    let raw = bytes(&e);
    // Seed the actual earlier destination schema, not the unrelated v1 CLI database.
    {
        let c = Connection::open(upgrade.db()).unwrap();
        c.execute_batch(include_str!("../src/migrations/registry-1.sql"))
            .unwrap();
        c.execute(
            "INSERT INTO migration_history VALUES(1,?1)",
            [sha(include_bytes!("../src/migrations/registry-1.sql"))],
        )
        .unwrap();
        c.execute_batch("PRAGMA application_id=1346982450; PRAGMA user_version=1;")
            .unwrap();
        c.execute(
            "INSERT INTO registry_snapshots(registry_id,digest,payload) VALUES(?1,?2,?3)",
            params![e.registry_id, sha(&raw), raw],
        )
        .unwrap();
    }
    for t in [&clean, &upgrade] {
        let mut s = RegistrySqliteStore::open(&t.db()).unwrap();
        let inserted = s.publish(&raw, &Access(true), &NoAuthority).unwrap();
        assert_eq!(inserted, t.db() == clean.db());
        assert!(s
            .publish(&bytes(&successor(&e)), &Access(true), &NoAuthority)
            .unwrap());
        assert!(!s.publish(&raw, &Access(true), &NoAuthority).unwrap());
        s.rebuild(&Access(true), &NoAuthority).unwrap();
        // Drop all writer handles before the read-only restart below.
    }
    let a = RegistrySqliteStore::open_read_only(&clean.db())
        .unwrap()
        .query_snapshot(&e.registry_id)
        .unwrap();
    let b = RegistrySqliteStore::open_read_only(&upgrade.db())
        .unwrap()
        .query_snapshot(&e.registry_id)
        .unwrap();
    for query in [
        Query::Entities { kind: None },
        Query::Relationships {
            subject: None,
            predicate: None,
        },
        Query::ExternalLinks {
            subject: "prj-r".into(),
        },
        Query::Graph {
            root: "prj-r".into(),
            predicate: None,
            direction: Direction::Both,
            max_depth: 10,
            max_nodes: 100,
            max_edges: 100,
        },
    ] {
        let mut r = Request {
            contract: portfolio_app::registry_query::CONTRACT.into(),
            knowledge: T9.into(),
            effective: T2.into(),
            stale_before: Some(T9.into()),
            limit: 100,
            cursor: None,
            query,
        };
        let expected = a.query(&r, &Access(true), &NoAuthority).unwrap();
        assert!(!expected["items"].as_array().unwrap().is_empty());
        if matches!(r.query, Query::ExternalLinks { .. }) {
            assert_eq!(
                expected["items"][0]["evidence"],
                serde_json::to_value(&e.evidence[0]).unwrap()
            );
            assert_eq!(expected["items"][0]["freshness"], "stale");
        }
        r.limit = 1;
        let mut collected = vec![];
        loop {
            let page = a.query(&r, &Access(true), &NoAuthority).unwrap();
            assert_eq!(page, b.query(&r, &Access(true), &NoAuthority).unwrap());
            collected.extend(page["items"].as_array().unwrap().iter().cloned());
            r.cursor = page["next_cursor"].as_str().map(str::to_owned);
            if r.cursor.is_none() {
                break;
            }
            assert!(b.query(&r, &Access(false), &NoAuthority).is_err());
        }
        assert_eq!(serde_json::json!(collected), expected["items"]);
        let denied = b.query(&r, &Access(false), &NoAuthority).unwrap();
        assert_eq!(denied["items"], serde_json::json!([]));
        assert_eq!(denied["source_coverage"], "unknown");
    }
    for t in [&clean, &upgrade] {
        let c = Connection::open(t.db()).unwrap();
        assert_eq!(count(&c, "registry_snapshots"), 2);
        assert_eq!(
            c.query_row(
                "SELECT payload FROM registry_snapshots WHERE id=1",
                [],
                |r| r.get::<_, Vec<u8>>(0)
            )
            .unwrap(),
            raw
        );
        assert_eq!(count(&c, "migration_history"), 2);
    }
}
