use portfolio_adapters::registry::RegistrySqliteStore;
use portfolio_app::publication::{map, repository_entity_id, Input};
use portfolio_app::registry::{NoAuthority, RegistryAccess};
use portfolio_app::registry_store::RegistryStore;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, ContentFile};
use portfolio_domain::registry::SourceRef;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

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

#[test]
fn real_stdio_session_discovers_calls_errors_and_rechecks_the_grant_per_call() {
    let dir = std::env::temp_dir().join(format!("mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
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
            sync_complete: true,
            candidates: &candidates,
            gaps: &[],
            retrieved_at: "2026-11-10T10:00:00Z",
            recorded_at: "2026-11-11T10:00:00Z",
        },
    )
    .unwrap()
    .envelope;
    let db = dir.join("r.sqlite");
    RegistrySqliteStore::open(&db)
        .unwrap()
        .publish(&serde_json::to_vec(&env).unwrap(), &Open, &NoAuthority)
        .unwrap();
    let all: Vec<SourceRef> = env.evidence.iter().map(|e| e.source.clone()).collect();
    let policy = dir.join("policy.json");
    std::fs::write(&policy, serde_json::to_vec(&all).unwrap()).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "mcp-serve".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            policy.as_os_str(),
            "2026-11-12T00:00:00Z".as_ref(),
            "2026-11-12T00:00:00Z".as_ref(),
            "2026-11-01T00:00:00Z".as_ref(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut rpc = |m: Value| -> Value {
        writeln!(stdin, "{m}").unwrap();
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    let init = rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}));
    assert_eq!(
        init["result"]["serverInfo"]["name"],
        "portfolio-intelligence"
    );
    let tools = rpc(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let names: Vec<_> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names.len(), 9);
    assert!(names.contains(&"get_portfolio_priorities".to_string()));
    assert!(names.contains(&"get_activity_candidates".to_string()));
    let call = |id: u64, name: &str, args: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});
    // No derived document reaches the MCP server in this slice: an empty, unavailable answer.
    let activity = rpc(call(30, "get_activity_candidates", json!({})));
    assert_eq!(
        activity["result"]["structuredContent"]["availability"],
        "missing_or_unavailable"
    );
    let dup = rpc(call(3, "identify_duplicates", json!({})));
    assert_eq!(dup["result"]["isError"], false);
    assert!(!dup["result"]["structuredContent"]["items"]
        .as_array()
        .unwrap()
        .is_empty());
    // Bad arguments are tool errors, not protocol errors, and the session survives.
    let bad = rpc(call(4, "get_project_context", json!({})));
    assert_eq!(bad["result"]["isError"], true);
    let bad = rpc(call(5, "identify_duplicates", json!({"surprise": 1})));
    assert_eq!(bad["result"]["isError"], true);
    // Revoke repository 2 mid-session: the next call must show no trace of it.
    let kept: Vec<_> = all
        .iter()
        .filter(|s| !s.record_id.contains('2'))
        .cloned()
        .collect();
    std::fs::write(&policy, serde_json::to_vec(&kept).unwrap()).unwrap();
    let after = rpc(call(6, "find_existing_capability", json!({})));
    assert!(!after.to_string().contains("repo-gh-2"));
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let _ = std::fs::remove_dir_all(&dir);
}
