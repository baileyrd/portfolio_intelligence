use portfolio_adapters::registry::RegistrySqliteStore;
use portfolio_app::publication::{map, repository_entity_id, Input};
use portfolio_app::registry::{NoAuthority, RegistryAccess};
use portfolio_app::registry_store::RegistryStore;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, ContentFile};
use portfolio_domain::registry::{Envelope, SourceRef};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n\n## Planned capabilities\n- `sso`: Single sign-on\n";
struct Open;
impl RegistryAccess for Open {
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
fn temp(name: &str) -> Temp {
    let dir = std::env::temp_dir().join(format!("capq-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Temp(dir)
}
fn record(id: u64) -> SyncRecord {
    let raw = format!(
        r#"{{"id":{id},"name":"r{id}","owner":{{"login":"o"}},"private":true,"archived":false,"fork":false}}"#
    );
    SyncRecord {
        id,
        content_sha256: format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&serde_json::from_str::<Value>(&raw).unwrap()).unwrap()
            )
        ),
        raw_json: raw,
        response_sha256: "r".into(),
        response_url: "https://api.github.com/x".into(),
        retrieved_at: "2026-11-10T10:00:00Z".into(),
    }
}
fn registry(repos: &[u64], complete: bool) -> Envelope {
    let records: Vec<_> = repos.iter().map(|&i| record(i)).collect();
    let candidates: Vec<_> = repos
        .iter()
        .flat_map(|&i| {
            extract(&ContentFile {
                repository_id: repository_entity_id(i),
                path: format!("docs/r{i}.md"),
                commit: "c1".into(),
                blob_id: format!("blob-{i}"),
                text: DOC.into(),
            })
            .0
        })
        .collect();
    map(
        None,
        &Input {
            registry_id: "reg",
            scope_id: "scope",
            records: &records,
            sync_complete: complete,
            candidates: &candidates,
            gaps: &[],
            retrieved_at: "2026-11-10T10:00:00Z",
            recorded_at: "2026-11-11T10:00:00Z",
        },
    )
    .unwrap()
    .envelope
}
/// Publish through the library (child 5 owns a publish command) and return db + readable sources.
fn database(dir: &Temp, name: &str, e: &Envelope) -> (PathBuf, Vec<SourceRef>) {
    let db = dir.0.join(format!("{name}.sqlite"));
    RegistrySqliteStore::open(&db)
        .unwrap()
        .publish(&serde_json::to_vec(e).unwrap(), &Open, &NoAuthority)
        .unwrap();
    (db, e.evidence.iter().map(|x| x.source.clone()).collect())
}
fn request(dir: &Temp, limit: usize, cursor: Value) -> PathBuf {
    let p = dir
        .0
        .join(format!("req-{limit}-{cursor}.json").replace(['"', ':'], "_"));
    std::fs::write(
        &p,
        json!({"contract":"portfolio-capability-query-v1","knowledge":"2026-11-12T00:00:00Z",
        "effective":"2026-11-12T00:00:00Z","stale_before":"2026-11-01T00:00:00Z","limit":limit,
        "max_provisions":10,"capability":null,"cursor":cursor})
        .to_string(),
    )
    .unwrap();
    p
}
fn policy(dir: &Temp, name: &str, sources: &[SourceRef]) -> PathBuf {
    let p = dir.0.join(format!("{name}-policy.json"));
    std::fs::write(&p, serde_json::to_vec(sources).unwrap()).unwrap();
    p
}
fn run(db: &Path, req: &Path, pol: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "capability-query".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            req.as_os_str(),
            pol.as_os_str(),
        ])
        .output()
        .unwrap()
}
fn body(o: &std::process::Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap()
}

#[test]
fn queries_a_published_registry_read_only_with_stable_labelled_json() {
    let dir = temp("ok");
    let (db, sources) = database(&dir, "a", &registry(&[1, 2], true));
    let pol = policy(&dir, "a", &sources);
    let before = (
        std::fs::read(&db).unwrap(),
        std::fs::metadata(&db).unwrap().modified().unwrap(),
    );
    let req = request(&dir, 50, Value::Null);
    let out = run(&db, &req, &pol);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = body(&out);
    assert_eq!(
        (
            v["contract"].as_str(),
            v["schema_version"].as_u64(),
            v["partial"].as_bool()
        ),
        (Some("portfolio-capability-query-v1"), Some(1), Some(false))
    );
    assert_eq!(v["capabilities"].as_array().unwrap().len(), 4);
    let p = &v["capabilities"][0]["provisions"][0];
    for k in [
        "status",
        "basis",
        "applicability",
        "selection",
        "stale",
        "evidence_ids",
        "repositories",
    ] {
        assert!(p.get(k).is_some(), "{k}");
    }
    assert_eq!(out.stdout, run(&db, &req, &pol).stdout, "stable output");
    let after = (
        std::fs::read(&db).unwrap(),
        std::fs::metadata(&db).unwrap().modified().unwrap(),
    );
    assert_eq!(before, after, "query must not modify the database");
}

#[test]
fn pagination_walks_every_capability_once() {
    let dir = temp("page");
    let (db, sources) = database(&dir, "a", &registry(&[1, 2], true));
    let pol = policy(&dir, "a", &sources);
    let (mut ids, mut cursor) = (vec![], Value::Null);
    loop {
        let v = body(&run(&db, &request(&dir, 1, cursor.clone()), &pol));
        ids.extend(
            v["capabilities"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["id"].as_str().unwrap().to_string()),
        );
        if v["next"].is_null() {
            break;
        }
        cursor = v["next"].clone();
    }
    assert_eq!(ids.len(), 4);
    assert_eq!(
        ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
        4
    );
}

#[test]
fn a_cursor_is_rejected_when_the_request_grant_or_visible_data_changes() {
    let dir = temp("stale");
    let (db, sources) = database(&dir, "a", &registry(&[1, 2], true));
    let pol = policy(&dir, "a", &sources);
    let first = body(&run(&db, &request(&dir, 1, Value::Null), &pol));
    assert_eq!(first["snapshot"].as_str().map(str::len), Some(64));
    let next = first["next"].clone();
    let rejected = |o: std::process::Output| {
        assert_eq!(o.status.code(), Some(1));
        assert!(o.stdout.is_empty());
        String::from_utf8_lossy(&o.stderr).into_owned()
    };
    // Unchanged request, grant and data: accepted.
    let second = run(&db, &request(&dir, 1, next.clone()), &pol);
    assert_eq!(second.status.code(), Some(0));
    assert_eq!(body(&second)["snapshot"], first["snapshot"]);
    // Changed request (page size).
    let changed_request = rejected(run(&db, &request(&dir, 2, next.clone()), &pol));
    // Changed grant between pages: repository 2 revoked.
    let revoked: Vec<_> = sources
        .iter()
        .filter(|s| s.record_id != "2" && !s.record_id.starts_with("docs/r2.md"))
        .cloned()
        .collect();
    let rev = policy(&dir, "rev", &revoked);
    let changed_grant = rejected(run(&db, &request(&dir, 1, next.clone()), &rev));
    // Changed visible data: a registry with another repository.
    let (other, other_sources) = database(&dir, "b", &registry(&[1, 2, 3], true));
    let opol = policy(&dir, "b", &other_sources);
    let changed_data = rejected(run(&other, &request(&dir, 1, next.clone()), &opol));
    // Forged binding with a real capability ID.
    let id = next.as_str().unwrap().split_once(':').unwrap().1;
    let forged = json!(format!("{}:{id}", "0".repeat(64)));
    let forged = rejected(run(&db, &request(&dir, 1, forged), &pol));
    // One diagnostic for every case: nothing tells a hidden change from any other.
    for e in [changed_grant, changed_data, forged] {
        assert_eq!(e, changed_request);
    }
}

#[test]
fn revoked_grant_equals_a_dataset_that_never_had_the_records() {
    let dir = temp("revoke");
    let (db_both, sources) = database(&dir, "both", &registry(&[1, 2], true));
    let (db_one, one_sources) = database(&dir, "one", &registry(&[1], true));
    let revoked: Vec<_> = sources
        .into_iter()
        .filter(|s| s.record_id != "2" && !s.record_id.starts_with("docs/r2.md"))
        .collect();
    let req = request(&dir, 50, Value::Null);
    let hidden = run(&db_both, &req, &policy(&dir, "rev", &revoked));
    let never = run(&db_one, &req, &policy(&dir, "one", &one_sources));
    assert_eq!(hidden.status.code(), Some(0));
    assert_eq!(hidden.stdout, never.stdout);
    assert!(!String::from_utf8_lossy(&hidden.stdout).contains("repo-gh-2"));
    // No grant at all: valid, empty, exit 0.
    let none = run(&db_both, &req, &policy(&dir, "none", &[]));
    assert_eq!(none.status.code(), Some(0));
    assert!(body(&none)["capabilities"].as_array().unwrap().is_empty());
}

#[test]
fn partial_registry_exits_two_with_a_valid_body() {
    let dir = temp("partial");
    let (db, sources) = database(&dir, "a", &registry(&[1], false));
    let out = run(
        &db,
        &request(&dir, 50, Value::Null),
        &policy(&dir, "a", &sources),
    );
    assert_eq!(out.status.code(), Some(2));
    let v = body(&out);
    assert_eq!(v["partial"], true);
    assert!(!v["capabilities"].as_array().unwrap().is_empty());
}

#[test]
fn invalid_requests_exit_one_with_no_success_body_and_create_nothing() {
    let dir = temp("bad");
    let (db, sources) = database(&dir, "a", &registry(&[1], true));
    let pol = policy(&dir, "a", &sources);
    let fails = |req: &PathBuf, db: &PathBuf| {
        let o = run(db, req, &pol);
        assert_eq!(o.status.code(), Some(1));
        assert!(o.stdout.is_empty() && !o.stderr.is_empty());
    };
    fails(&request(&dir, 0, Value::Null), &db);
    fails(&request(&dir, 101, Value::Null), &db);
    fails(&request(&dir, 5, json!("cap-hidden-or-unknown")), &db);
    let wrong = dir.0.join("wrong.json");
    std::fs::write(&wrong, r#"{"contract":"portfolio-registry-query-v1"}"#).unwrap();
    fails(&wrong, &db);
    let missing = dir.0.join("missing.sqlite");
    fails(&request(&dir, 5, Value::Null), &missing);
    assert!(!missing.exists());
}

#[test]
fn help_lists_the_command() {
    let out = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout)
        .contains("capability-query DATABASE REGISTRY_ID REQUEST_JSON POLICY_JSON"));
}
