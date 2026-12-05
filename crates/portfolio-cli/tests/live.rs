//! Process-level live flow through the real binary with a stand-in `curl`.
#![cfg(unix)]
use serde_json::{json, Value};
use std::{os::unix::fs::PermissionsExt, process::Command};
const TOKEN: &str = "synthetic-secret-token";
const BODY: &str = r#"[{"id":1,"owner":{"login":"acme"},"name":"a","private":true,"archived":false,"fork":false},{"id":9,"owner":{"login":"acme"},"name":"not-allowlisted","private":true,"archived":false,"fork":false}]"#;

struct Env(std::path::PathBuf);
impl Env {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("portfolio-live-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"scope_id":"s","grant_revision":"1","token_env":"PI_TEST_TOKEN","organizations":["acme"],"allowed_owners":["acme"],"repository_ids":[1]}"#,
        )
        .unwrap();
        Self(dir)
    }
    fn curl(&self, exit: i32) {
        let response = format!("HTTP/1.1 200 OK\r\nETag: \"v1\"\r\n\r\n{BODY}");
        std::fs::write(self.0.join("canned"), response).unwrap();
        let script = format!(
            "#!/bin/sh\nenv > '{d}/env'\ncat > '{d}/stdin'\ncat '{d}/canned'\nexit {exit}\n",
            d = self.0.display()
        );
        let path = self.0.join("curl");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    /// A stand-in `curl` that answers by URL, for flows that read several routes.
    fn curl_routes(&self, routes: &[(&str, &str)]) {
        let mut cases = String::new();
        for (index, (pattern, body)) in routes.iter().enumerate() {
            let file = self.0.join(format!("route{index}"));
            std::fs::write(&file, format!("HTTP/1.1 200 OK\r\n\r\n{body}")).unwrap();
            cases += &format!("  {pattern}) cat '{}' ;;\n", file.display());
        }
        let script = format!(
            "#!/bin/sh\ncat > '{d}/stdin'\nurl=$(sed -n 's/^url = \"\\(.*\\)\"$/\\1/p' '{d}/stdin')\ncase \"$url\" in\n{cases}  *) exit 22 ;;\nesac\n",
            d = self.0.display()
        );
        let path = self.0.join("curl");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn run(&self, command: &str, token: bool) -> (i32, Value, String) {
        self.run_with(command, &[], token)
    }
    /// `extra` are file names inside the test directory, appended as arguments.
    fn run_with(&self, command: &str, extra: &[&str], token: bool) -> (i32, Value, String) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"));
        cmd.args([command])
            .args([self.0.join("config.json"), self.0.join("db.sqlite")])
            .args(extra.iter().map(|name| self.0.join(name)))
            .env("PORTFOLIO_CURL", self.0.join("curl"))
            .env_remove("PI_TEST_TOKEN");
        if token {
            cmd.env("PI_TEST_TOKEN", TOKEN);
        }
        let out = cmd.output().unwrap();
        let (stdout, stderr) = (
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        );
        assert!(!stdout.contains(TOKEN) && !stderr.contains(TOKEN));
        let json = serde_json::from_str(&stdout).unwrap_or(Value::Null);
        (out.status.code().unwrap(), json, stderr)
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn sync_then_query_returns_only_allowlisted_repositories() {
    let env = Env::new("flow");
    env.curl(0);
    let (code, report, _) = env.run("sync", true);
    assert_eq!(code, 0);
    assert_eq!(report["complete"], true);
    assert_eq!(report["new_inputs"], 1);
    assert_eq!(report["endpoints"][0]["status"], "complete");
    let (code, repos, _) = env.run("repos", true);
    assert_eq!(code, 0);
    let list = repos["repositories"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["full_name"], "acme/a");
    assert_eq!(repos["view"], "sync_input_history");
    let (code, city, _) = env.run("city", true);
    assert_eq!(
        (code, &city["contract"]),
        (0, &Value::from("portfolio-city-v2"))
    );
    let building = &city["repositories"][0];
    assert_eq!(city["repositories"].as_array().unwrap().len(), 1);
    assert_eq!(building["full_name"], "acme/a");
    // Nothing but repository metadata is synced yet, so activity is not observed.
    assert!(building["open_pr_count"].is_null() && building["pushed_at"].is_null());
    // A repeat refresh with an unchanged body adds no input versions.
    let (code, again, _) = env.run("sync", true);
    assert_eq!((code, again["new_inputs"].as_u64()), (0, Some(0)));
}
#[test]
fn curl_child_inherits_neither_the_token_nor_other_environment() {
    let env = Env::new("env");
    env.curl(0);
    let out = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .arg("sync")
        .args([env.0.join("config.json"), env.0.join("db.sqlite")])
        .env("PORTFOLIO_CURL", env.0.join("curl"))
        .env("PI_TEST_TOKEN", TOKEN)
        .env("PI_UNRELATED_SECRET", "unrelated-secret-value")
        .env("SYSTEMROOT", "C:\\Windows")
        .env("WINDIR", "C:\\Windows")
        .output()
        .unwrap();
    assert!(out.status.success());
    let child_env = std::fs::read_to_string(env.0.join("env")).unwrap();
    for leaked in [
        TOKEN,
        "PI_TEST_TOKEN",
        "PI_UNRELATED_SECRET",
        "unrelated-secret-value",
    ] {
        assert!(
            !child_env.contains(leaked),
            "child environment leaked {leaked}"
        );
    }
    assert!(
        child_env.contains("PATH="),
        "executable lookup variable is kept"
    );
    for kept in ["SYSTEMROOT=C:\\Windows", "WINDIR=C:\\Windows"] {
        assert!(
            child_env.lines().any(|l| l == kept),
            "Windows networking variable {kept} is kept"
        );
    }
    let stdin = std::fs::read_to_string(env.0.join("stdin")).unwrap();
    assert!(stdin.contains(&format!("Authorization: Bearer {TOKEN}")));
}
#[test]
fn interrupted_sync_exits_two_and_reports_stale() {
    let env = Env::new("stale");
    env.curl(28);
    let (code, report, _) = env.run("sync", true);
    assert_eq!(code, 2);
    assert_eq!(report["complete"], false);
    assert_eq!(report["endpoints"][0]["status"], "stale");
    assert_eq!(report["endpoints"][0]["reason"], "unavailable");
}
#[test]
fn missing_token_or_database_fails_without_output() {
    let env = Env::new("errors");
    env.curl(0);
    let (code, json, stderr) = env.run("sync", false);
    assert_eq!((code, json), (1, Value::Null));
    assert!(stderr.contains("PI_TEST_TOKEN"));
    for command in ["repos", "city"] {
        let (code, json, stderr) = env.run(command, true);
        assert_eq!((code, json), (1, Value::Null));
        assert!(stderr.contains("run sync first"));
    }
}

#[test]
fn token_variable_aliasing_a_forwarded_name_is_refused_before_spawn() {
    let env = Env::new("alias");
    env.curl(0);
    for name in ["NO_PROXY", "no_proxy", "PATH", "Https_Proxy", "SystemRoot"] {
        std::fs::write(
            env.0.join("config.json"),
            format!(
                r#"{{"scope_id":"s","grant_revision":"1","token_env":"{name}","organizations":["acme"],"allowed_owners":["acme"],"repository_ids":[1]}}"#
            ),
        )
        .unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
            .arg("sync")
            .args([env.0.join("config.json"), env.0.join("db.sqlite")])
            .env("PORTFOLIO_CURL", env.0.join("curl"))
            .env(name, TOKEN)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{name}");
        assert!(out.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("dedicated variable") && !stderr.contains(TOKEN));
        assert!(!env.0.join("env").exists(), "curl was spawned for {name}");
    }
}

#[test]
fn activity_snapshot_fills_the_city_and_is_bound_to_its_grant() {
    let env = Env::new("activity");
    env.curl(0);
    assert_eq!(env.run("sync", true).0, 0);
    // Before any activity read, open work is not observed.
    let (_, city, _) = env.run("city", true);
    assert!(city["repositories"][0]["open_pr_count"].is_null());

    env.curl_routes(&[
        (
            "*/repos/acme/a/issues[?]state=open*page=1",
            r#"[{"number":1,"user":{"login":"octo-dev","type":"User"}},
                {"number":2,"user":{"login":"build-bot[bot]","type":"Bot"},"pull_request":{}}]"#,
        ),
        (
            "*/repos/acme/a/commits/HEAD/check-runs[?]per_page=100",
            r#"{"total_count":2,"check_runs":[{"status":"completed","conclusion":"success"},
                {"status":"in_progress","conclusion":null}]}"#,
        ),
        (
            "*/repos/acme/a/pulls/2/reviews[?]per_page=100",
            r#"[{"user":{"id":7},"state":"CHANGES_REQUESTED"}]"#,
        ),
        ("*/repos/acme/a", r#"{"id":1,"open_issues_count":2}"#),
    ]);
    let (code, report, _) = env.run_with("activity", &["activity.json"], true);
    assert_eq!(code, 0);
    assert_eq!(report["contract"], "portfolio-activity-v2");
    assert_eq!(
        (report["observed"].as_u64(), report["unavailable"].as_u64()),
        (Some(1), Some(0))
    );
    assert!(!env.0.join("activity.json.partial").exists());

    let (code, city, _) = env.run_with("city", &["activity.json"], true);
    let building = &city["repositories"][0];
    assert_eq!(code, 0);
    assert_eq!(
        (
            building["open_pr_count"].as_u64(),
            building["open_issue_count"].as_u64()
        ),
        (Some(1), Some(1))
    );
    assert_eq!(building["authors"][0]["login"], "build-bot[bot]");
    assert_eq!(building["authors"][0]["account_type"], "Bot");
    assert_eq!(building["ci_state"], "pending");
    assert_eq!(
        (
            building["review"]["awaiting_review"].as_u64(),
            building["review"]["changes_requested"].as_u64(),
            building["review"]["approved"].as_u64()
        ),
        (Some(0), Some(1), Some(0))
    );
    // Activity keeps the time it was read, apart from metadata sync time.
    assert!(building["activity_retrieved_at"].is_string());
    assert!(city["activity_generated_at"].is_string());

    // A grant change makes the old snapshot unusable rather than silently shown.
    let config = env.0.join("config.json");
    let bumped = std::fs::read_to_string(&config)
        .unwrap()
        .replace(r#""grant_revision":"1""#, r#""grant_revision":"2""#);
    std::fs::write(&config, bumped).unwrap();
    let (code, json, stderr) = env.run_with("city", &["activity.json"], true);
    assert_eq!((code, json), (1, Value::Null));
    assert!(stderr.contains("run activity again"));
}

#[test]
fn development_snapshot_is_written_atomically_bound_to_its_grant_and_keeps_only_dates_and_logins() {
    let env = Env::new("development");
    env.curl(0);
    assert_eq!(env.run("sync", true).0, 0);
    env.curl_routes(&[
        (
            "*/repos/acme/a/commits[?]per_page=100",
            r#"[{"author":{"login":"octo-dev","type":"User"},"commit":{"message":"secret plans","committer":{"date":"2026-11-20T09:00:00Z","email":"x@example.invalid"}}}]"#,
        ),
        ("*/repos/acme/a/releases[?]per_page=100", "[]"),
        ("*/repos/acme/a/pulls[?]state=all*", "[]"),
        (
            "*/repos/acme/a",
            r#"{"id":1,"archived":false,"fork":false,"pushed_at":"2026-11-30T00:00:00Z"}"#,
        ),
    ]);
    let (code, report, _) = env.run_with("development", &["development.json"], true);
    assert_eq!(code, 0);
    assert_eq!(report["contract"], "portfolio-development-v1");
    assert_eq!(
        (report["observed"].as_u64(), report["unavailable"].as_u64()),
        (Some(1), Some(0))
    );
    assert!(!env.0.join("development.json.partial").exists());
    let text = std::fs::read_to_string(env.0.join("development.json")).unwrap();
    assert!(text.contains("octo-dev") && text.contains("2026-11-20T09:00:00Z"));
    assert!(!text.contains("secret plans") && !text.contains("example.invalid"));
    assert!(!text.contains(TOKEN));
}

#[test]
fn development_appends_to_a_separate_history_and_refuses_the_sync_database() {
    let env = Env::new("development-history");
    env.curl(0);
    assert_eq!(env.run("sync", true).0, 0);
    env.curl_routes(&[
        (
            "*/repos/acme/a/commits[?]per_page=100",
            r#"[{"author":{"login":"octo-dev","type":"User"},"commit":{"committer":{"date":"2026-11-20T09:00:00Z"}}}]"#,
        ),
        ("*/repos/acme/a/releases[?]per_page=100", "[]"),
        ("*/repos/acme/a/pulls[?]state=all*", "[]"),
        (
            "*/repos/acme/a",
            r#"{"id":1,"archived":false,"fork":false,"pushed_at":"2026-11-30T00:00:00Z"}"#,
        ),
    ]);
    let args = ["development.json", "history.sqlite"];
    let (code, report, stderr) = env.run_with("development", &args, true);
    assert_eq!(
        (code, report["history_appended"].as_bool()),
        (0, Some(true)),
        "{stderr}"
    );
    // A second run differs by generated_at, so it is a second history row.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let (_, report, _) = env.run_with("development", &args, true);
    assert_eq!(report["history_appended"].as_bool(), Some(true));
    let store = portfolio_adapters::development_store::DevelopmentSqliteStore::open(
        &env.0.join("history.sqlite"),
    )
    .unwrap();
    assert_eq!(store.count().unwrap(), 2);
    // The same file for output and history would overwrite the history: refused up front.
    let before = std::fs::read(env.0.join("history.sqlite")).unwrap();
    for spelling in ["history.sqlite", "./history.sqlite"] {
        let (code, _, stderr) = env.run_with("development", &["history.sqlite", spelling], true);
        assert_eq!(code, 1, "{stderr}");
    }
    assert_eq!(before, std::fs::read(env.0.join("history.sqlite")).unwrap());
    // A symlink to the output, existing or dangling, is the same destination.
    for target in ["linked.json", "later.json"] {
        let link = env.0.join(format!("{target}.link"));
        std::os::unix::fs::symlink(env.0.join(target), &link).unwrap();
        if target == "linked.json" {
            std::fs::write(env.0.join(target), "{}").unwrap();
        }
        let name = link.file_name().unwrap().to_str().unwrap().to_owned();
        let (code, _, stderr) = env.run_with("development", &[target, &name], true);
        assert_eq!(code, 1, "{stderr}");
    }
    assert_eq!(std::fs::read(env.0.join("linked.json")).unwrap(), b"{}");
    assert!(!env.0.join("later.json").exists());
    // Output may not be the input sync database or the config either, however reached; both inputs
    // stay byte-identical and nothing is replaced.
    let inputs = ["db.sqlite", "config.json"];
    let before: Vec<_> = inputs
        .iter()
        .map(|n| std::fs::read(env.0.join(n)).unwrap())
        .collect();
    std::os::unix::fs::symlink(env.0.join("db.sqlite"), env.0.join("db.link")).unwrap();
    for target in ["db.sqlite", "./db.sqlite", "db.link", "config.json"] {
        let (code, _, stderr) = env.run_with("development", &[target], true);
        assert_eq!(code, 1, "{target}: {stderr}");
        assert!(stderr.contains("same file"), "{target}: {stderr}");
    }
    let after: Vec<_> = inputs
        .iter()
        .map(|n| std::fs::read(env.0.join(n)).unwrap())
        .collect();
    assert_eq!(before, after);
    // The sync database is not a history file: refused, no output written.
    let (code, _, _) = env.run_with("development", &["refused.json", "db.sqlite"], true);
    assert_eq!(code, 1);
    assert!(!env.0.join("refused.json").exists());
}

#[test]
fn development_exits_two_and_writes_an_incomplete_snapshot_when_the_source_is_down() {
    let env = Env::new("development-down");
    env.curl(0);
    assert_eq!(env.run("sync", true).0, 0);
    // Every request fails: the repository is unavailable, never reported as empty.
    env.curl_routes(&[]);
    let (code, report, _) = env.run_with("development", &["development.json"], true);
    assert_eq!(report["observed"].as_u64(), Some(0));
    assert_eq!(report["unavailable"].as_u64(), Some(1));
    assert_eq!((code, report["complete"].as_bool()), (2, Some(false)));
}

/// A one-repository registry (acme/a, ID 1), published through the library, plus a policy that
/// lets the CLI read all of its evidence.
fn registry_for_derive(dir: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf, String) {
    use portfolio_adapters::registry::RegistrySqliteStore;
    use portfolio_app::{
        publication::{map, repository_entity_id, Input},
        registry::{NoAuthority, RegistryAccess},
        registry_store::RegistryStore,
        sync::SyncRecord,
    };
    use portfolio_domain::registry::SourceRef;
    use sha2::{Digest, Sha256};
    struct Open;
    impl RegistryAccess for Open {
        fn can_read(&self, _: &SourceRef) -> bool {
            true
        }
    }
    let raw = r#"{"id":1,"name":"a","owner":{"login":"acme"},"private":true,"archived":false,"fork":false}"#;
    let record = SyncRecord {
        id: 1,
        content_sha256: format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&serde_json::from_str::<Value>(raw).unwrap()).unwrap()
            )
        ),
        raw_json: raw.into(),
        response_sha256: "r".into(),
        response_url: "https://api.github.com/x".into(),
        retrieved_at: "2026-11-10T10:00:00Z".into(),
    };
    // An entity is visible only through a claim, so the repository documents one capability.
    let candidates = portfolio_domain::content::extract(&portfolio_domain::content::ContentFile {
        repository_id: repository_entity_id(1),
        path: "docs/a.md".into(),
        commit: "c1".into(),
        blob_id: "blob-1".into(),
        text: "## Capabilities\n- `gw`: Routes HTTP requests\n".into(),
    })
    .0;
    let envelope = map(
        None,
        &Input {
            registry_id: "reg",
            scope_id: "scope",
            records: &[record],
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
        .publish(&serde_json::to_vec(&envelope).unwrap(), &Open, &NoAuthority)
        .unwrap();
    let policy = dir.join("policy.json");
    let sources: Vec<_> = envelope.evidence.iter().map(|e| e.source.clone()).collect();
    std::fs::write(&policy, serde_json::to_vec(&sources).unwrap()).unwrap();
    (db, policy, repository_entity_id(1))
}

#[test]
fn derive_verifies_the_binding_and_writes_advisory_candidates_deterministically() {
    let env = Env::new("derive");
    env.curl(0);
    assert_eq!(env.run("sync", true).0, 0);
    env.curl_routes(&[
        (
            "*/repos/acme/a/commits[?]per_page=100",
            r#"[{"author":{"login":"octo-dev","type":"User"},"commit":{"committer":{"date":"2025-01-01T00:00:00Z"}}}]"#,
        ),
        ("*/repos/acme/a/releases[?]per_page=100", "[]"),
        ("*/repos/acme/a/pulls[?]state=all*", "[]"),
        (
            "*/repos/acme/a",
            r#"{"id":1,"archived":false,"fork":false,"pushed_at":"2026-11-30T00:00:00Z"}"#,
        ),
    ]);
    assert_eq!(
        env.run_with("development", &["development.json"], true).0,
        0
    );
    let (db, policy, repo_entity) = registry_for_derive(&env.0);

    let derive = |extra: &[&str], out: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"));
        cmd.arg("derive")
            .args([
                env.0.join("config.json"),
                env.0.join("development.json"),
                db.clone(),
            ])
            .arg("reg")
            .args([policy.clone(), env.0.join(out)])
            .args(extra)
            .env_remove("PI_TEST_TOKEN")
            .env("PI_TEST_TOKEN", TOKEN);
        let o = cmd.output().unwrap();
        (
            o.status.code().unwrap(),
            serde_json::from_slice::<Value>(&o.stdout).unwrap_or(Value::Null),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    };
    let (code, summary, stderr) = derive(&["--now", "2026-12-04T00:00:00Z"], "derived.json");
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(summary["contract"], "portfolio-development-derived-v1");
    assert_eq!(
        (
            summary["observations"].as_u64(),
            summary["links"].as_u64(),
            summary["dormancy"].as_u64()
        ),
        (Some(1), Some(1), Some(1))
    );
    let first = std::fs::read(env.0.join("derived.json")).unwrap();
    let doc: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(doc["advisory"], true);
    assert_eq!(doc["window_days"], 180);
    let snapshot_bytes = std::fs::read(env.0.join("development.json")).unwrap();
    let snapshot: Value = serde_json::from_slice(&snapshot_bytes).unwrap();
    assert_eq!(doc["source_binding"], snapshot["binding"]);
    assert_eq!(doc["snapshot_sha256"].as_str().map(str::len), Some(64));
    assert_eq!(doc["observations"][0]["kind"], "meaningful_work");
    assert_eq!(doc["links"][0]["label"], "unverified_name_match");
    assert_eq!(doc["links"][0]["project_id"], repo_entity);
    assert_eq!(doc["dormancy"][0]["repo_id"], 1);
    // Same inputs, same bytes.
    assert_eq!(
        derive(&["--now", "2026-12-04T00:00:00Z"], "again.json").0,
        0
    );
    assert_eq!(first, std::fs::read(env.0.join("again.json")).unwrap());
    // A snapshot with a full page in an observed source was not made by `development`: refused.
    let mut forged = snapshot.clone();
    let events: Vec<Value> = (0..100)
        .map(|_| json!({"at": "2025-01-01T00:00:00Z", "actor": null}))
        .collect();
    forged["repositories"][0]["commits"] = json!({"observed": events});
    let original = std::fs::read(env.0.join("development.json")).unwrap();
    std::fs::write(env.0.join("development.json"), forged.to_string()).unwrap();
    let (code, _, stderr) = derive(&[], "forged.json");
    assert_eq!(code, 1, "{stderr}");
    assert!(!env.0.join("forged.json").exists());
    std::fs::write(env.0.join("development.json"), original).unwrap();
    // agent-query reads the derived document with no token, under the current binding.
    let agent_query = |name: &str, contract: &str| {
        let request = env.0.join(format!("{name}-request.json"));
        std::fs::write(
            &request,
            json!({"contract": contract, "knowledge": "2026-12-04T00:00:00Z",
                "effective": "2026-12-04T00:00:00Z", "stale_before": "2026-01-01T00:00:00Z",
                "limit": 50, "cursor": null, "query": {"type": "get_activity_candidates"}})
            .to_string(),
        )
        .unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
            .arg("agent-query")
            .args([db.clone(), "reg".into(), request, policy.clone()])
            .args([env.0.join("config.json"), env.0.join("derived.json")])
            .env_remove("PI_TEST_TOKEN")
            .output()
            .unwrap();
        (
            o.status.code().unwrap(),
            serde_json::from_slice::<Value>(&o.stdout).unwrap_or(Value::Null),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    };
    let (code, answer, stderr) = agent_query("visible", "portfolio-agent-query-v2");
    assert_eq!(code, 0, "{stderr}");
    let items = answer["items"].as_array().unwrap();
    assert!(items
        .iter()
        .any(|i| i["kind"] == "activity_observation" && i["advisory"] == true));
    assert!(items.iter().any(|i| i["kind"] == "dormancy_candidate"));
    assert_eq!(agent_query("old", "portfolio-agent-query-v1").0, 1);
    // A wider window removes the candidate; a zero window is refused.
    let (code, _, _) = derive(
        &["--now", "2026-12-04T00:00:00Z", "--window-days", "2000"],
        "wide.json",
    );
    let wide: Value =
        serde_json::from_slice(&std::fs::read(env.0.join("wide.json")).unwrap()).unwrap();
    assert_eq!(
        (code, wide["dormancy"].as_array().map(Vec::len)),
        (0, Some(0))
    );
    let (code, _, _) = derive(&["--window-days", "0"], "zero.json");
    assert_eq!(code, 1);
    assert!(!env.0.join("zero.json").exists());

    // A policy that reads nothing hides every entity: no link candidate can name one (D43).
    std::fs::write(&policy, "[]").unwrap();
    let (code, hidden, _) = derive(&["--now", "2026-12-04T00:00:00Z"], "hidden.json");
    assert_eq!((code, hidden["links"].as_u64()), (0, Some(0)));
    let (code, none, _) = agent_query("hidden", "portfolio-agent-query-v2");
    assert_eq!(
        (
            code,
            none["items"].as_array().map(Vec::len),
            none["availability"].as_str()
        ),
        (0, Some(0), Some("available_or_unknown"))
    );

    // A grant change makes the snapshot unusable and writes nothing.
    let config = env.0.join("config.json");
    let bumped = std::fs::read_to_string(&config)
        .unwrap()
        .replace(r#""grant_revision":"1""#, r#""grant_revision":"2""#);
    std::fs::write(&config, bumped).unwrap();
    let (code, _, stderr) = derive(&[], "stale.json");
    assert_eq!(code, 1);
    assert!(stderr.contains("run development again"));
    assert!(!env.0.join("stale.json").exists());
    // The same change makes the derived document foreign to agent-query: an error, not an empty answer.
    let (code, _, stderr) = agent_query("stale", "portfolio-agent-query-v2");
    assert_eq!(code, 1);
    assert!(stderr.contains("another scope or grant"), "{stderr}");
}
