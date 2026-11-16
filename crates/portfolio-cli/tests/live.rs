//! Process-level live flow through the real binary with a stand-in `curl`.
#![cfg(unix)]
use serde_json::Value;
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
    fn run(&self, command: &str, token: bool) -> (i32, Value, String) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"));
        cmd.args([command])
            .args([self.0.join("config.json"), self.0.join("db.sqlite")])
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
        (0, &Value::from("portfolio-city-v1"))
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
