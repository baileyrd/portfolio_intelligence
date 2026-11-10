use portfolio_adapters::registry::RegistrySqliteStore;
use portfolio_app::{registry::*, registry_query::*, registry_store::RegistryStore};
use portfolio_domain::registry::{Envelope, SourceRef};
use serde_json::{json, Value};
use std::{path::PathBuf, process::Command};
struct Access;
impl RegistryAccess for Access {
    fn can_read(&self, _: &SourceRef) -> bool {
        true
    }
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn query_cli_restores_partial_views_rechecks_policy_and_keeps_database_unchanged() {
    let temp =
        Temp(std::env::temp_dir().join(format!("registry-query-cli-{}", std::process::id())));
    std::fs::create_dir(&temp.0).unwrap();
    let db = temp.0.join("registry.sqlite");
    let req = temp.0.join("request.json");
    let policy = temp.0.join("policy.json");
    let mut e: Envelope =
        serde_json::from_slice(include_bytes!("../../../contracts/v2/example.json")).unwrap();
    e.illustrative = false;
    // Keep one private record outside the operator's local read policy.
    let mut private = e.evidence[0].clone();
    private.id = "hidden-evidence".into();
    private.source.record_id = "hidden-record".into();
    e.evidence.push(private);
    RegistrySqliteStore::open(&db)
        .unwrap()
        .publish(&serde_json::to_vec(&e).unwrap(), &Access, &NoAuthority)
        .unwrap();
    let original = std::fs::read(&db).unwrap();
    let store = RegistrySqliteStore::open_read_only(&db).unwrap();
    let mut r = Request {
        contract: CONTRACT.into(),
        knowledge: "2026-11-10T00:00:00Z".into(),
        effective: "2026-11-10T00:00:00Z".into(),
        stale_before: None,
        limit: 1,
        cursor: None,
        query: Query::Entities { kind: None },
    };
    std::fs::write(&req, serde_json::to_vec(&r).unwrap()).unwrap();
    std::fs::write(
        &policy,
        serde_json::to_vec(&vec![&e.evidence[0].source]).unwrap(),
    )
    .unwrap();
    let invoke = || {
        Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
            .args([
                "registry-query".as_ref(),
                db.as_os_str(),
                e.registry_id.as_ref(),
                req.as_os_str(),
                policy.as_os_str(),
            ])
            .output()
            .unwrap()
    };
    let first = invoke();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let out: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(out["items"].as_array().unwrap().len(), 1);
    assert!(out["next_cursor"].is_string());
    assert!(!String::from_utf8_lossy(&first.stdout).contains("hidden-record"));
    struct Allowed(SourceRef);
    impl RegistryAccess for Allowed {
        fn can_read(&self, s: &SourceRef) -> bool {
            s == &self.0
        }
    }
    let access = Allowed(e.evidence[0].source.clone());
    // Same app query, no parallel CLI registry. Whole-envelope restore still fails closed.
    assert!(store
        .restore(&e.registry_id, None, &access, &NoAuthority)
        .is_err());
    assert_eq!(
        store
            .query_snapshot(&e.registry_id)
            .unwrap()
            .query(&r, &access, &NoAuthority)
            .unwrap(),
        out
    );
    r.cursor = out["next_cursor"].as_str().map(str::to_owned);
    std::fs::write(&req, serde_json::to_vec(&r).unwrap()).unwrap();
    std::fs::write(&policy, b"[]").unwrap();
    let revoked = invoke();
    assert!(!revoked.status.success());
    assert!(revoked.stdout.is_empty());
    r.cursor = None;
    std::fs::write(&req, serde_json::to_vec(&r).unwrap()).unwrap();
    let denied = invoke();
    assert!(denied.status.success());
    let out: Value = serde_json::from_slice(&denied.stdout).unwrap();
    assert_eq!(out["items"], json!([]));
    assert_eq!(out["next_cursor"], Value::Null);
    assert_eq!(std::fs::read(&db).unwrap(), original);
    assert!(!temp.0.join("registry.sqlite-wal").exists());
    // Query-load follows the existing snapshot integrity and lineage checks.
    assert!(store.query_snapshot("absent").is_err());
}
