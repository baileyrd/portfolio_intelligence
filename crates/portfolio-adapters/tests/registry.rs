use portfolio_adapters::{read_fixture, SqliteStore};
use portfolio_app::{identify_overlaps, project_context, PortfolioStore};
use portfolio_domain::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
static NEXT: AtomicUsize = AtomicUsize::new(0);
fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/portfolio-v1.json")
}
fn sample() -> Portfolio {
    read_fixture(&fixture()).unwrap()
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "portfolio-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn bundled_sqlite_includes_page_cache_disclosure_fix() {
    // RUSTSEC-2026-0459: standard bundled SQLite is patched in 3.54.0.
    assert!(
        rusqlite::version_number() >= 3_054_000,
        "SQLite {}",
        rusqlite::version()
    );
}
#[test]
fn pinned_evidence_and_overlap_are_reproducible() {
    let p = sample();
    assert_eq!(p.repositories.len(), 4);
    assert_eq!(p.evidence.len(), 10);
    let r = identify_overlaps(&p);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].capability, "cargo-dependency-inventory");
    assert!(!r[0].verified_duplicate);
    assert_eq!(r[0].evidence_ids.len(), 2);
    assert!(r[0].confidence_reason.contains("plan"));
}
#[test]
fn persists_across_restart_and_repeat_import() {
    let t = Temp::new();
    let db = t.0.join("registry.sqlite");
    let p = sample();
    {
        let mut s = SqliteStore::open(&db).unwrap();
        assert!(s.ingest(&p).unwrap());
    }
    let mut s = SqliteStore::open(&db).unwrap();
    assert!(!s.ingest(&p).unwrap());
    assert_eq!(
        s.load().unwrap().repositories[0].revision,
        p.repositories[0].revision
    );
}
#[test]
fn interrupted_transaction_preserves_previous_snapshot() {
    let t = Temp::new();
    let db = t.0.join("registry.sqlite");
    let p = sample();
    let mut s = SqliteStore::open(&db).unwrap();
    s.ingest(&p).unwrap();
    drop(s);
    {
        let mut c = rusqlite::Connection::open(&db).unwrap();
        let tx = c.transaction().unwrap();
        tx.execute(
            "INSERT INTO snapshots(digest,payload) VALUES('unfinished','{}')",
            [],
        )
        .unwrap();
    }
    assert_eq!(
        SqliteStore::open(&db)
            .unwrap()
            .load()
            .unwrap()
            .projects
            .len(),
        4
    );
}
#[test]
fn invalid_import_does_not_replace_valid_snapshot() {
    let t = Temp::new();
    let mut s = SqliteStore::open(&t.0.join("db")).unwrap();
    let mut p = sample();
    s.ingest(&p).unwrap();
    p.observations[0].evidence_id = "missing".into();
    assert!(s.ingest(&p).is_err());
    assert_eq!(
        s.load().unwrap().observations[0].evidence_id,
        "rusty-mill-0"
    );
}
#[test]
fn rejects_future_fixture_and_database_schemas() {
    let mut p = sample();
    p.schema_version = 2;
    assert!(p.validate().is_err());
    let t = Temp::new();
    let db = t.0.join("db");
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch("PRAGMA user_version=2")
        .unwrap();
    assert!(SqliteStore::open(&db).is_err());
}
#[test]
fn rejected_future_schema_preserves_database_and_journal_mode() {
    let t = Temp::new();
    let db = t.0.join("future.sqlite");
    {
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch("PRAGMA journal_mode=DELETE; CREATE TABLE future_data(value TEXT); INSERT INTO future_data VALUES('preserve me'); PRAGMA user_version=2;").unwrap();
    }
    let before = std::fs::read(&db).unwrap();
    for _ in 0..2 {
        assert!(SqliteStore::open(&db).is_err());
        assert!(SqliteStore::open_read_only(&db).is_err());
        assert!(
            std::fs::read(&db).unwrap() == before,
            "rejection changed database bytes"
        );
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!db.with_file_name(format!("future.sqlite{suffix}")).exists());
        }
        let c = rusqlite::Connection::open(&db).unwrap();
        let mode: String = c
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        let version: i64 = c
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "delete");
        assert_eq!(version, 2);
        assert_eq!(
            c.query_row("SELECT value FROM future_data", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "preserve me"
        );
    }
}
#[test]
fn rejects_unsupported_claims_and_duplicate_ids() {
    let mut p = sample();
    p.observations[0].excerpt = "invented evidence".into();
    assert!(p.validate().is_err());
    let mut p = sample();
    p.projects.push(p.projects[0].clone());
    assert!(p.validate().is_err());
}
#[test]
fn rejects_wrong_source_revision_and_relationship() {
    let mut p = sample();
    p.evidence[0].revision = "0".repeat(40);
    assert!(p.validate().is_err());
    let mut p = sample();
    p.relationships[0].evidence_ids = vec!["missing".into()];
    assert!(p.validate().is_err());
}
#[test]
fn supports_many_to_many_and_repositoryless_projects() {
    let mut p = sample();
    let mut project = p.projects[0].clone();
    project.id = "research".into();
    p.projects.push(project);
    p.project_repositories.push(ProjectRepository {
        project_id: "converge".into(),
        repository_id: p.repositories[0].id.clone(),
        classification: Classification::Inferred,
    });
    p.validate().unwrap();
    let t = Temp::new();
    let db = t.0.join("registry.sqlite");
    {
        let mut store = SqliteStore::open(&db).unwrap();
        let port: &mut dyn PortfolioStore = &mut store;
        assert!(port.ingest(&p).unwrap());
    }
    let mut store = SqliteStore::open(&db).unwrap();
    let port: &mut dyn PortfolioStore = &mut store;
    assert!(!port.ingest(&p).unwrap());
    let restored = port.load().unwrap();
    assert_eq!(
        serde_json::to_value(&restored).unwrap(),
        serde_json::to_value(&p).unwrap()
    );
    let p = restored;
    assert!(project_context(&p, "research")
        .unwrap()
        .repositories
        .is_empty());
    assert_eq!(
        project_context(&p, "converge").unwrap().repositories.len(),
        2
    );
}
#[test]
fn context_does_not_invent_activity_or_decisions() {
    let c = project_context(&sample(), "converge").unwrap();
    assert_eq!(c.project.lifecycle, Lifecycle::Unknown);
    assert!(!c.missing.is_empty());
    assert!(project_context(&sample(), "absent").is_err());
}
#[test]
fn corrupted_snapshot_is_rejected() {
    let t = Temp::new();
    let db = t.0.join("db");
    let mut s = SqliteStore::open(&db).unwrap();
    s.ingest(&sample()).unwrap();
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute("UPDATE snapshots SET payload='{}'", [])
        .unwrap();
    assert!(s.load().is_err());
}
#[test]
fn forged_docx_text_is_rejected() {
    let mut p = sample();
    let i = p
        .evidence
        .iter()
        .position(|e| e.path.ends_with(".docx"))
        .unwrap();
    p.evidence[i].content.push_str(" fabricated");
    let path = fixture().parent().unwrap().join(format!(
        "forged-{}.json",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, serde_json::to_vec(&p).unwrap()).unwrap();
    let result = read_fixture(&path);
    std::fs::remove_file(path).unwrap();
    assert!(result.is_err());
}
#[test]
fn artifact_traversal_is_rejected() {
    let mut p = sample();
    p.evidence[0].artifact = "../Cargo.toml".into();
    let path = fixture().parent().unwrap().join(format!(
        "traversal-{}.json",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, serde_json::to_vec(&p).unwrap()).unwrap();
    let result = read_fixture(&path);
    std::fs::remove_file(path).unwrap();
    assert!(result.is_err());
}
