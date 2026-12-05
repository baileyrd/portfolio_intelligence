use portfolio_adapters::registry::RegistrySqliteStore;
use portfolio_app::publication::{map, repository_entity_id, Input};
use portfolio_app::registry::{NoAuthority, RegistryAccess};
use portfolio_app::registry_store::RegistryStore;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, ContentFile};
use portfolio_domain::registry::SourceRef;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::process::Command;

const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n";
struct Open;
impl RegistryAccess for Open {
    fn can_read(&self, _: &SourceRef) -> bool {
        true
    }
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

fn publish(dir: &std::path::Path, complete: bool) -> (std::path::PathBuf, Vec<SourceRef>) {
    let records: Vec<_> = [1, 2].map(record).into();
    let candidates: Vec<_> = [1u64, 2]
        .iter()
        .flat_map(|&i| {
            extract(&ContentFile {
                repository_id: repository_entity_id(i),
                path: format!("docs/r{i}.md"),
                commit: "c1".into(),
                blob_id: format!("b{i}"),
                text: DOC.into(),
            })
            .0
        })
        .collect();
    let env = map(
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
    .envelope;
    let db = dir.join(format!("r{complete}.sqlite"));
    RegistrySqliteStore::open(&db)
        .unwrap()
        .publish(&serde_json::to_vec(&env).unwrap(), &Open, &NoAuthority)
        .unwrap();
    (db, env.evidence.iter().map(|e| e.source.clone()).collect())
}
fn cli(
    dir: &std::path::Path,
    db: &std::path::Path,
    sources: &[SourceRef],
    choice: &Value,
    board: &std::path::Path,
) -> (Option<i32>, Value) {
    let policy = dir.join("pol.json");
    std::fs::write(&policy, serde_json::to_vec(sources).unwrap()).unwrap();
    let sel = dir.join("sel.json");
    std::fs::write(&sel, choice.to_string()).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "plan-preview".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            policy.as_os_str(),
            sel.as_os_str(),
            board.as_os_str(),
        ])
        .output()
        .unwrap();
    (
        o.status.code(),
        serde_json::from_slice(&o.stdout).unwrap_or(Value::Null),
    )
}

#[test]
fn previews_from_a_board_export_without_writing_anything() {
    let dir = std::env::temp_dir().join(format!("plan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (db, sources) = publish(&dir, true);
    let pid = repository_entity_id(1);
    let board = dir.join("board.json");
    let cards =
        json!([{"number":1,"title":"Other","project":"portfolio_intelligence","column":"ready"}]);
    std::fs::write(&board, cards.to_string()).unwrap();
    // Read the current answer through the agent-query surface, as an owner's tool would.
    let req = dir.join("req.json");
    std::fs::write(&req, json!({"contract":"portfolio-agent-query-v2","knowledge":"2026-11-12T00:00:00Z","effective":"2026-11-12T00:00:00Z","stale_before":"2026-11-01T00:00:00Z","limit":100,"cursor":null,"query":{"type":"recommend_next_action","project":pid}}).to_string()).unwrap();
    let pol = dir.join("p0.json");
    std::fs::write(&pol, serde_json::to_vec(&sources).unwrap()).unwrap();
    let q = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "agent-query".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            req.as_os_str(),
            pol.as_os_str(),
        ])
        .output()
        .unwrap();
    let a: Value = serde_json::from_slice(&q.stdout).unwrap();
    let key = a["items"][0]["key"].as_str().unwrap();
    let choice = json!({"project":pid,"key":key,"snapshot":a["snapshot"],"board_project":"portfolio_intelligence","knowledge":"2026-11-12T00:00:00Z","effective":"2026-11-12T00:00:00Z","stale_before":"2026-11-01T00:00:00Z"});
    let (code, v) = cli(&dir, &db, &sources, &choice, &board);
    assert_eq!(
        (code, v["outcome"].as_str(), v["board"].as_str()),
        (Some(0), Some("proposed"), Some("checked"))
    );
    assert_eq!(
        std::fs::read_to_string(&board).unwrap(),
        cards.to_string(),
        "the board export is untouched"
    );
    // A missing board is unavailable, not empty.
    let (_, v) = cli(&dir, &db, &sources, &choice, &dir.join("absent.json"));
    assert_eq!(v["board"], "unavailable");
    // Unknown fields in the selection are refused.
    let mut bad = choice.clone();
    bad["extra"] = json!(1);
    assert_eq!(cli(&dir, &db, &sources, &bad, &board).0, Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}
