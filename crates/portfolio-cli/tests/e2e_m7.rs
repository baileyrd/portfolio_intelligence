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
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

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

const K: &str = "2026-11-12T00:00:00Z";
const STALE: &str = "2026-11-01T00:00:00Z";
const QUERIES: [&str; 8] = [
    "find_existing_capability",
    "find_similar_projects",
    "get_project_context",
    "identify_duplicates",
    "recommend_consolidation",
    "get_portfolio_priorities",
    "explain_project_relationships",
    "recommend_next_action",
];

fn registry(dir: &Path) -> (PathBuf, Vec<SourceRef>) {
    let ids = [1u64, 2, 3, 4];
    let records: Vec<_> = ids.iter().map(|&i| record(i)).collect();
    let candidates: Vec<_> = ids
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
    let db = dir.join("registry.sqlite");
    RegistrySqliteStore::open(&db)
        .unwrap()
        .publish(&serde_json::to_vec(&env).unwrap(), &Open, &NoAuthority)
        .unwrap();
    (db, env.evidence.iter().map(|e| e.source.clone()).collect())
}
fn query_args(name: &str, project: &str) -> Value {
    match name {
        "find_similar_projects"
        | "get_project_context"
        | "explain_project_relationships"
        | "recommend_next_action" => json!({ "project": project }),
        _ => json!({}),
    }
}
fn agent_query(
    dir: &Path,
    db: &Path,
    policy: &Path,
    name: &str,
    project: &str,
) -> (Option<i32>, Value) {
    let (code, stdout) = agent_query_raw(dir, db, policy, name, project);
    (code, serde_json::from_slice(&stdout).unwrap_or(Value::Null))
}
/// The exit status and the exact bytes written to stdout.
fn agent_query_raw(
    dir: &Path,
    db: &Path,
    policy: &Path,
    name: &str,
    project: &str,
) -> (Option<i32>, Vec<u8>) {
    let req = dir.join(format!("q-{name}.json"));
    let mut query = query_args(name, project);
    query["type"] = json!(name);
    std::fs::write(&req, json!({"contract":"portfolio-agent-query-v2","knowledge":K,"effective":K,"stale_before":STALE,"limit":100,"cursor":null,"query":query}).to_string()).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "agent-query".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            req.as_os_str(),
            policy.as_os_str(),
        ])
        .output()
        .unwrap();
    (o.status.code(), o.stdout)
}
fn mcp_all(db: &Path, policy: &Path, project: &str) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "mcp-serve".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            policy.as_os_str(),
            K.as_ref(),
            K.as_ref(),
            STALE.as_ref(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut results = Vec::new();
    for (i, name) in QUERIES.iter().enumerate() {
        let m = json!({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":name,"arguments":query_args(name, project)}});
        writeln!(stdin, "{m}").unwrap();
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        results.push(
            serde_json::from_str::<Value>(&line).unwrap()["result"]["structuredContent"].clone(),
        );
    }
    // Ending the session by closing stdin is a clean exit: there is nothing in flight to cancel.
    drop(stdin);
    assert!(child.wait().unwrap().success());
    results
}
fn workbench(dir: &Path, db: &Path, policy: &Path) -> (Option<i32>, String) {
    let out = dir.join("wb.html");
    let o = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "workbench".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            policy.as_os_str(),
            out.as_os_str(),
            K.as_ref(),
            K.as_ref(),
            STALE.as_ref(),
        ])
        .output()
        .unwrap();
    (
        o.status.code(),
        std::fs::read_to_string(&out).unwrap_or_default(),
    )
}
/// Parse the JSON bundle embedded in a generated workbench page.
fn embedded_bundle(page: &str) -> Value {
    const OPEN: &str = "<script id=\"data\" type=\"application/json\">";
    let start = page.find(OPEN).expect("data script present") + OPEN.len();
    let len = page[start..].find("</script>").expect("data script closed");
    serde_json::from_str(&page[start..start + len]).expect("embedded bundle is JSON")
}
fn write_policy(dir: &Path, name: &str, sources: &[SourceRef]) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, serde_json::to_vec(sources).unwrap()).unwrap();
    p
}

#[test]
fn one_cohort_through_the_api_mcp_workbench_and_planning_preview() {
    let dir = std::env::temp_dir().join(format!("e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (db, sources) = registry(&dir);
    let policy = write_policy(&dir, "all.json", &sources);
    let project = repository_entity_id(1);

    // All eight v1 queries answer through the API; the same answers come back through MCP.
    let t = Instant::now();
    let api: Vec<Value> = QUERIES
        .iter()
        .map(|q| {
            let (code, v) = agent_query(&dir, &db, &policy, q, &project);
            assert_eq!(code, Some(0), "{q}");
            v
        })
        .collect();
    let api_ms = t.elapsed().as_millis();
    let t = Instant::now();
    let mcp = mcp_all(&db, &policy, &project);
    let mcp_ms = t.elapsed().as_millis();
    for (i, q) in QUERIES.iter().enumerate() {
        assert_eq!(api[i]["contract"], "portfolio-agent-query-v2", "{q}");
        assert_eq!(api[i], mcp[i], "API and MCP agree for {q}");
    }
    assert!(
        !api[0]["items"].as_array().unwrap().is_empty(),
        "capability search finds claims"
    );
    assert!(
        !api[3]["items"].as_array().unwrap().is_empty(),
        "comparison finds duplicate candidates"
    );
    assert!(
        api[5]["items"].as_array().unwrap().is_empty(),
        "no objectives claimed, so no priorities are invented"
    );
    assert!(api[3]["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["verified_duplicate"] == false));

    // The workbench holds the same answers.
    let t = Instant::now();
    let (code, page) = workbench(&dir, &db, &policy);
    let wb_ms = t.elapsed().as_millis();
    assert_eq!(code, Some(0));
    assert!(!page.contains("http://") && !page.contains("https://"));
    // The page holds the same answers as the API, not merely the same schema name.
    let bundle = embedded_bundle(&page);
    assert_eq!(bundle["schema"], "portfolio-workbench-v2");
    assert_eq!(bundle["partial"], false);
    assert_eq!(bundle["truncated"], false);
    for (key, i) in [
        ("capabilities", 0),
        ("duplicates", 3),
        ("consolidation", 4),
        ("priorities", 5),
    ] {
        assert_eq!(
            bundle[key], api[i]["items"],
            "workbench {key} matches the API"
        );
    }
    let detail = bundle["details"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == project.as_str())
        .expect("selected project is in the bundle");
    assert_eq!(detail["context"], api[2]["items"][0], "context");
    for (key, i) in [("similar", 1), ("relationships", 6), ("next_actions", 7)] {
        assert_eq!(
            detail[key], api[i]["items"],
            "workbench {key} matches the API"
        );
    }

    // Planning preview from the first next-action row, from the same answer.
    let row = &api[7]["items"][0];
    let choice = dir.join("choice.json");
    std::fs::write(&choice, json!({"project":project,"key":row["key"],"snapshot":api[7]["snapshot"],"board_project":"portfolio_intelligence","knowledge":K,"effective":K,"stale_before":STALE}).to_string()).unwrap();
    let board = dir.join("board.json");
    std::fs::write(&board, "[]").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "plan-preview".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            policy.as_os_str(),
            choice.as_os_str(),
            board.as_os_str(),
        ])
        .output()
        .unwrap();
    let preview: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(
        (
            preview["outcome"].as_str(),
            preview["actions_taken"].as_array().map(Vec::len)
        ),
        (Some("proposed"), Some(0))
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), "[]");

    // Resource cost, recorded in docs/M7-ACCEPTANCE.md. Bounds are generous; this is a smoke budget.
    let bytes: usize = api.iter().map(|v| v.to_string().len()).sum();
    eprintln!(
        "COST api_ms={api_ms} mcp_ms={mcp_ms} workbench_ms={wb_ms} api_bytes={bytes} page_bytes={}",
        page.len()
    );
    assert!(api_ms < 20_000 && mcp_ms < 20_000 && wb_ms < 20_000);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_revoked_source_disappears_from_every_surface() {
    let dir = std::env::temp_dir().join(format!("e2e-acl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (db, sources) = registry(&dir);
    let kept: Vec<_> = sources
        .iter()
        .filter(|s| s.record_id != "2" && !s.record_id.starts_with("docs/r2.md"))
        .cloned()
        .collect();
    let policy = write_policy(&dir, "kept.json", &kept);
    let project = repository_entity_id(1);
    // Each surface must answer successfully and still show the retained repository, so an error or
    // a deny-everything regression cannot satisfy the absence check below.
    let mut surfaces: Vec<(String, String)> = Vec::new();
    for q in QUERIES {
        let (code, out) = agent_query(&dir, &db, &policy, q, &project);
        assert_eq!(code, Some(0), "api {q} succeeds after revocation");
        surfaces.push((format!("api {q}"), out.to_string()));
    }
    for (q, out) in QUERIES.iter().zip(mcp_all(&db, &policy, &project)) {
        assert!(out.is_object(), "mcp {q} returns structured content");
        surfaces.push((format!("mcp {q}"), out.to_string()));
    }
    let (code, page) = workbench(&dir, &db, &policy);
    assert_eq!(code, Some(0), "workbench builds after revocation");
    surfaces.push(("workbench".into(), page));
    for (name, text) in &surfaces {
        assert!(
            !text.contains("repo-gh-2") && !text.contains("r2.md"),
            "{name} shows the revoked source"
        );
    }
    for name in [
        "api get_project_context",
        "mcp get_project_context",
        "workbench",
    ] {
        let text = &surfaces.iter().find(|(n, _)| n == name).unwrap().1;
        assert!(
            text.contains("repo-gh-1"),
            "{name} keeps the retained repository"
        );
    }
    // Asking for the revoked project directly is the same empty answer as an unknown one.
    let hidden = agent_query(
        &dir,
        &db,
        &policy,
        "get_project_context",
        &repository_entity_id(2),
    )
    .1;
    let unknown = agent_query(&dir, &db, &policy, "get_project_context", "repo-gh-999").1;
    assert_eq!(hidden["items"], unknown["items"]);
    assert_eq!(hidden["availability"], "missing_or_unavailable");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn backup_restore_and_corruption_never_return_a_wrong_answer() {
    let dir = std::env::temp_dir().join(format!("e2e-rec-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (db, sources) = registry(&dir);
    let policy = write_policy(&dir, "all.json", &sources);
    let project = repository_entity_id(1);
    let before = agent_query(&dir, &db, &policy, "get_project_context", &project).1;
    // Backup is a file copy of the closed database; the copy answers identically.
    let backup = dir.join("backup.sqlite");
    std::fs::copy(&db, &backup).unwrap();
    assert_eq!(
        agent_query(&dir, &backup, &policy, "get_project_context", &project).1,
        before
    );
    // Corrupt the live file: an error and no output, never a partial or wrong answer.
    let bytes = std::fs::read(&db).unwrap();
    std::fs::write(&db, &bytes[..bytes.len() / 2]).unwrap();
    let (code, stdout) = agent_query_raw(&dir, &db, &policy, "get_project_context", &project);
    assert_eq!(code, Some(1));
    assert!(stdout.is_empty(), "a failed query writes nothing to stdout");
    // Restore from the backup and the original answer returns.
    std::fs::copy(&backup, &db).unwrap();
    assert_eq!(
        agent_query(&dir, &db, &policy, "get_project_context", &project).1,
        before
    );
    let _ = std::fs::remove_dir_all(&dir);
}
