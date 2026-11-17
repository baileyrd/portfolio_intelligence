//! Process-level publish flow: stand-in curl for sync, file-backed extraction, real binary.
#![cfg(unix)]
use portfolio_domain::content::{extract, ContentFile};
use serde_json::{json, Value};
use std::{os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

const BODY: &str = r#"[{"id":1,"owner":{"login":"acme"},"name":"a","private":true,"archived":false,"fork":false}]"#;
const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n\n## Planned capabilities\n- `sso`: Single sign-on\n";

struct Env(PathBuf);
impl Env {
    fn new(tag: &str, curl_exit: i32) -> Self {
        let dir = std::env::temp_dir().join(format!("portfolio-pub-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"scope_id":"s","grant_revision":"1","token_env":"PI_TEST_TOKEN","organizations":["acme"],"allowed_owners":["acme"],"repository_ids":[1]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("canned"),
            format!("HTTP/1.1 200 OK\r\nETag: \"v1\"\r\n\r\n{BODY}"),
        )
        .unwrap();
        let curl = dir.join("curl");
        std::fs::write(
            &curl,
            format!(
                "#!/bin/sh\ncat > /dev/null\ncat '{}/canned'\nexit {curl_exit}\n",
                dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self(dir)
    }
    fn p(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn run(&self, args: &[PathBuf]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
            .args(args)
            .env("PORTFOLIO_CURL", self.p("curl"))
            .env("PI_TEST_TOKEN", "synthetic-secret-token")
            .output()
            .unwrap()
    }
    fn cli(&self, args: &[&str]) -> std::process::Output {
        let args: Vec<PathBuf> = args
            .iter()
            .map(|a| {
                if a.ends_with(".json") || a.ends_with(".sqlite") {
                    self.p(a)
                } else {
                    PathBuf::from(a)
                }
            })
            .collect();
        self.run(&args)
    }
    /// Readable sources for the sync record and the document evidence, as the operator would list.
    fn policy(&self, extraction: &Value, name: &str) {
        let repos: Value =
            serde_json::from_slice(&self.cli(&["repos", "config.json", "sync.sqlite"]).stdout)
                .unwrap();
        let url = repos["repositories"][0]["response_url"].clone();
        let mut sources = vec![
            json!({"source":"github","scope_id":"s","record_id":"1","revision":null,"locator":url}),
        ];
        for c in extraction["candidates"].as_array().unwrap() {
            let e = &c["evidence"];
            let s = json!({"source":"github","scope_id":"s",
                "record_id":format!("{}@{}#{}", e["path"].as_str().unwrap(), e["blob_id"].as_str().unwrap(), e["sha256"].as_str().unwrap()),
                "revision":e["commit"],"locator":format!("{}#L{}", e["path"].as_str().unwrap(), e["line"])});
            if !sources.contains(&s) {
                sources.push(s);
            }
        }
        std::fs::write(self.p(name), serde_json::to_vec(&sources).unwrap()).unwrap();
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn extraction() -> Value {
    let (candidates, gaps) = extract(&ContentFile {
        repository_id: "repo-gh-1".into(),
        path: "README.md".into(),
        commit: "c1".into(),
        blob_id: "b1".into(),
        text: DOC.into(),
    });
    assert!(gaps.is_empty());
    json!({"retrieved_at":"2026-11-10T10:00:00Z","candidates":candidates,"gaps":[]})
}
fn publish(env: &Env, policy: &str) -> std::process::Output {
    env.cli(&[
        "publish",
        "config.json",
        "sync.sqlite",
        "registry.sqlite",
        "reg",
        "extraction.json",
        policy,
    ])
}

#[test]
fn publish_then_query_needs_no_hand_edited_fixture_and_replay_is_a_no_op() {
    let env = Env::new("flow", 0);
    assert_eq!(
        env.cli(&["sync", "config.json", "sync.sqlite"])
            .status
            .code(),
        Some(0)
    );
    let ex = extraction();
    std::fs::write(env.p("extraction.json"), ex.to_string()).unwrap();
    env.policy(&ex, "policy.json");
    let out = publish(&env, "policy.json");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (
            report["outcome"].as_str(),
            report["sync_complete"].as_bool()
        ),
        (Some("published"), Some(true))
    );
    // The published registry answers capability queries through the real CLI.
    std::fs::write(
        env.p("req.json"),
        json!({"contract":"portfolio-capability-query-v1","knowledge":"2999-01-01T00:00:00Z","effective":"2999-01-01T00:00:00Z",
        "stale_before":"2026-01-01T00:00:00Z","limit":50,"max_provisions":10,"capability":null,"cursor":null}).to_string(),
    )
    .unwrap();
    let q = env.cli(&[
        "capability-query",
        "registry.sqlite",
        "reg",
        "req.json",
        "policy.json",
    ]);
    assert_eq!(
        q.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&q.stderr)
    );
    let view: Value = serde_json::from_slice(&q.stdout).unwrap();
    assert_eq!(view["capabilities"].as_array().unwrap().len(), 2);
    // Replaying identical inputs changes nothing.
    let again: Value = serde_json::from_slice(&publish(&env, "policy.json").stdout).unwrap();
    assert_eq!(again["outcome"], "unchanged");
    let q2 = env.cli(&[
        "capability-query",
        "registry.sqlite",
        "reg",
        "req.json",
        "policy.json",
    ]);
    assert_eq!(
        q.stdout, q2.stdout,
        "same registry head after a no-op publish"
    );
}

#[test]
fn denied_grant_and_bad_input_write_nothing() {
    let env = Env::new("deny", 0);
    env.cli(&["sync", "config.json", "sync.sqlite"]);
    let ex = extraction();
    std::fs::write(env.p("extraction.json"), ex.to_string()).unwrap();
    std::fs::write(env.p("none.json"), "[]").unwrap();
    let out = publish(&env, "none.json");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    assert!(
        !env.p("registry.sqlite.journal").exists(),
        "nothing journalled"
    );
    // Unknown fields and a missing sync database fail closed.
    std::fs::write(
        env.p("bad.json"),
        r#"{"retrieved_at":"x","candidates":[],"gaps":[],"extra":1}"#,
    )
    .unwrap();
    env.policy(&ex, "policy.json");
    let bad = env.cli(&[
        "publish",
        "config.json",
        "sync.sqlite",
        "registry.sqlite",
        "reg",
        "bad.json",
        "policy.json",
    ]);
    assert_eq!(bad.status.code(), Some(1));
    let no_sync = env.cli(&[
        "publish",
        "config.json",
        "absent.sqlite",
        "registry.sqlite",
        "reg",
        "extraction.json",
        "policy.json",
    ]);
    assert_eq!(no_sync.status.code(), Some(1));
}

#[test]
fn incomplete_sync_publishes_an_explicit_gap_and_exits_two() {
    let env = Env::new("partial", 28);
    assert_eq!(
        env.cli(&["sync", "config.json", "sync.sqlite"])
            .status
            .code(),
        Some(2)
    );
    std::fs::write(
        env.p("extraction.json"),
        json!({"retrieved_at":"2026-11-10T10:00:00Z","candidates":[],"gaps":[]}).to_string(),
    )
    .unwrap();
    std::fs::write(env.p("policy.json"), "[]").unwrap();
    let out = publish(&env, "policy.json");
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["sync_complete"], false);
}

#[test]
fn help_lists_publish() {
    let out = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("publish CONFIG_JSON SYNC_DATABASE REGISTRY_DATABASE REGISTRY_ID EXTRACTION_JSON POLICY_JSON"));
}

#[test]
fn publish_reads_version_one_and_two_extraction_files_and_rejects_others() {
    let env = Env::new("versions", 0);
    env.cli(&["sync", "config.json", "sync.sqlite"]);
    let ex = extraction();
    env.policy(&ex, "policy.json");
    // Version 1 files carry no schema_version; version 2 adds it and the D73 gap kinds.
    let mut v2 = ex.clone();
    v2["schema_version"] = json!(2);
    v2["gaps"] = json!([["repo-gh-1", {"path": "", "line": null, "kind": "no_docs"}],
        ["repo-gh-1", {"path": "", "line": null, "kind": "too_many_gaps"}]]);
    for (version, file) in [(1, ex.clone()), (2, v2)] {
        std::fs::write(env.p("extraction.json"), file.to_string()).unwrap();
        let out = publish(&env, "policy.json");
        assert_eq!(
            out.status.code(),
            Some(0),
            "v{version}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    for version in [0, 3] {
        let mut bad = ex.clone();
        bad["schema_version"] = json!(version);
        std::fs::write(env.p("extraction.json"), bad.to_string()).unwrap();
        let out = publish(&env, "policy.json");
        assert_eq!(out.status.code(), Some(1), "v{version}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("schema_version"));
    }
}

#[test]
fn policy_command_lists_exactly_the_sources_publish_needs() {
    let env = Env::new("policy", 0);
    env.cli(&["sync", "config.json", "sync.sqlite"]);
    let ex = extraction();
    std::fs::write(env.p("extraction.json"), ex.to_string()).unwrap();
    env.policy(&ex, "expected.json");
    let out = env.cli(&[
        "policy",
        "config.json",
        "sync.sqlite",
        "extraction.json",
        "policy.draft.json",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let read = |name: &str| {
        let mut v: Vec<Value> =
            serde_json::from_slice(&std::fs::read(env.p(name)).unwrap()).unwrap();
        v.sort_by_key(Value::to_string);
        v
    };
    assert_eq!(read("policy.draft.json"), read("expected.json"));
    // The operator's approval is saving the reviewed draft under its own name.
    std::fs::copy(env.p("policy.draft.json"), env.p("policy.json")).unwrap();
    assert_eq!(publish(&env, "policy.json").status.code(), Some(0));
    assert!(!env.p("policy.draft.json.partial").exists());
}

#[test]
fn policy_command_refuses_an_unsupported_extraction_version() {
    let env = Env::new("policy-bad", 0);
    env.cli(&["sync", "config.json", "sync.sqlite"]);
    std::fs::write(
        env.p("extraction.json"),
        json!({"schema_version": 9, "retrieved_at": "2026-11-10T10:00:00Z", "candidates": [], "gaps": []}).to_string(),
    )
    .unwrap();
    let out = env.cli(&[
        "policy",
        "config.json",
        "sync.sqlite",
        "extraction.json",
        "policy.json",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!env.p("policy.json").exists());
}

#[test]
fn policy_command_refuses_to_write_a_ready_to_use_file() {
    let env = Env::new("policy-name", 0);
    env.cli(&["sync", "config.json", "sync.sqlite"]);
    std::fs::write(env.p("extraction.json"), extraction().to_string()).unwrap();
    let out = env.cli(&[
        "policy",
        "config.json",
        "sync.sqlite",
        "extraction.json",
        "policy.json",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!env.p("policy.json").exists());
}

#[test]
fn an_extraction_keyed_by_decimal_repository_id_attaches() {
    // `extract` writes the decimal GitHub ID; the registry knows the repository as `repo-gh-1`.
    let env = Env::new("decimal", 0);
    env.cli(&["sync", "config.json", "sync.sqlite"]);
    let (candidates, _) = extract(&ContentFile {
        repository_id: "1".into(),
        path: "README.md".into(),
        commit: "c1".into(),
        blob_id: "b1".into(),
        text: DOC.into(),
    });
    let ex = json!({"schema_version": 2, "retrieved_at": "2026-11-10T10:00:00Z", "candidates": candidates, "gaps": [["1", {"path": "docs/x.md", "line": null, "kind": "missing"}]]});
    std::fs::write(env.p("extraction.json"), ex.to_string()).unwrap();
    env.policy(&ex, "policy.json");
    let out = publish(&env, "policy.json");
    assert_eq!(out.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["unmapped_repositories"], json!([]));
}

#[test]
fn no_command_reads_an_unreviewed_draft_as_a_policy() {
    let env = Env::new("draft-use", 0);
    env.cli(&["sync", "config.json", "sync.sqlite"]);
    std::fs::write(env.p("extraction.json"), extraction().to_string()).unwrap();
    let drafted = env.cli(&[
        "policy",
        "config.json",
        "sync.sqlite",
        "extraction.json",
        "policy.draft.json",
    ]);
    assert_eq!(drafted.status.code(), Some(0));
    let refused = |out: std::process::Output| {
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("unreviewed draft"));
    };
    refused(publish(&env, "policy.draft.json"));
    assert!(!env.p("registry.sqlite").exists() && !env.p("registry.sqlite.journal").exists());
    // Saving the reviewed draft under another name is the approval (D77).
    std::fs::copy(env.p("policy.draft.json"), env.p("policy.json")).unwrap();
    assert_eq!(publish(&env, "policy.json").status.code(), Some(0));
    std::fs::write(env.p("req.json"), "{}").unwrap();
    for command in ["capability-query", "registry-query"] {
        refused(env.cli(&[
            command,
            "registry.sqlite",
            "reg",
            "req.json",
            "policy.draft.json",
        ]));
    }
}
