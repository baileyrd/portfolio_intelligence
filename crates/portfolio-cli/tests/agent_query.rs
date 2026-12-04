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
    let dir = std::env::temp_dir().join(format!("agentq-{name}-{}", std::process::id()));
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
        json!({"contract":"portfolio-agent-query-v1","knowledge":"2026-11-12T00:00:00Z",
        "effective":"2026-11-12T00:00:00Z","stale_before":"2026-11-01T00:00:00Z","limit":limit,
        "cursor":cursor,"query":{"type":"identify_duplicates"}})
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
            "agent-query".as_ref(),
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
fn answers_duplicate_candidates_read_only_and_exits_2_when_partial() {
    let dir = temp("ok");
    let (db, sources) = database(&dir, "a", &registry(&[1, 2], true));
    let pol = policy(&dir, "a", &sources);
    let before = std::fs::read(&db).unwrap();
    let out = run(&db, &request(&dir, 50, Value::Null), &pol);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = body(&out);
    assert_eq!(v["contract"], "portfolio-agent-query-v1");
    assert!(v["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["verified_duplicate"] == false));
    assert_eq!(before, std::fs::read(&db).unwrap(), "queries never write");
    let (pdb, psrc) = database(&dir, "p", &registry(&[1, 2], false));
    let ppol = policy(&dir, "p", &psrc);
    let out = run(&pdb, &request(&dir, 50, Value::Null), &ppol);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(body(&out)["partial"], true);
}

#[test]
fn a_revoked_source_and_a_bad_cursor_leave_no_trace() {
    let dir = temp("deny");
    let (db, sources) = database(&dir, "a", &registry(&[1, 2], true));
    let kept: Vec<_> = sources
        .iter()
        .filter(|s| !s.record_id.contains('2'))
        .cloned()
        .collect();
    let pol = policy(&dir, "a", &kept);
    let out = run(&db, &request(&dir, 50, Value::Null), &pol);
    assert!(!String::from_utf8_lossy(&out.stdout).contains("repo-gh-2"));
    let out = run(&db, &request(&dir, 1, json!("bogus:1")), &pol);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid or changed query cursor"));
}

#[test]
fn a_contract_mismatch_exits_1_with_no_output() {
    let dir = temp("version");
    let (db, sources) = database(&dir, "a", &registry(&[1], true));
    let pol = policy(&dir, "a", &sources);
    let req = request(&dir, 10, Value::Null);
    let mut v: Value = serde_json::from_slice(&std::fs::read(&req).unwrap()).unwrap();
    v["contract"] = json!("portfolio-agent-query-v0");
    std::fs::write(&req, v.to_string()).unwrap();
    let out = run(&db, &req, &pol);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}
