//! `extract` through the real binary with a stand-in `curl` that answers by URL.
#![cfg(unix)]
use serde_json::{json, Value};
use std::{os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

const TOKEN: &str = "synthetic-secret-token";
const COMMIT: &str = "cccccccccccccccccccccccccccccccccccccccc";
const ROOT: &str = "dddddddddddddddddddddddddddddddddddddddd";
const DOCS: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const README: &str = "## Capabilities\n- `docs.read`: reads docs\n";
const README_ID: &str = "59d9904309834043e67dd7b3346cb8c84d7e5649";
const ARCH: &str = "## Capabilities\n- `docs.write`: writes docs\n";
const ARCH_ID: &str = "210ba4dad91ebffb427940e38ac71ff1b6e9b647";
const API: &str = "https://api.github.com/repos/acme/tool";

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |a, b| a << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..=c.len() {
            out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
        out.extend(std::iter::repeat_n('=', 3 - c.len()));
    }
    out
}
fn tree(sha: &str, entries: Value) -> Value {
    json!({"sha": sha, "truncated": false, "tree": entries})
}
fn blob(id: &str, text: &str) -> Value {
    json!({"sha": id, "encoding": "base64", "size": text.len(), "content": b64(text.as_bytes())})
}
/// Every route a successful extraction reads, as (URL suffix, status, body).
fn world() -> Vec<(String, u16, Value)> {
    let entry = |name: &str, mode: &str, kind: &str, sha: &str, size: Option<usize>| {
        let mut e = json!({"path": name, "mode": mode, "type": kind, "sha": sha});
        if let Some(size) = size {
            e["size"] = json!(size);
        }
        e
    };
    vec![
        (
            "".into(),
            200,
            json!({"id": 7, "owner": {"login": "acme"}, "name": "tool"}),
        ),
        (
            "/git/ref/heads/main".into(),
            200,
            json!({"ref": "refs/heads/main", "object": {"type": "commit", "sha": COMMIT}}),
        ),
        (
            format!("/git/commits/{COMMIT}"),
            200,
            json!({"sha": COMMIT, "tree": {"sha": ROOT}}),
        ),
        (
            format!("/git/trees/{ROOT}"),
            200,
            tree(
                ROOT,
                json!([
                    entry("README.md", "100644", "blob", README_ID, Some(README.len())),
                    entry("docs", "040000", "tree", DOCS, None),
                ]),
            ),
        ),
        (
            format!("/git/trees/{DOCS}"),
            200,
            tree(
                DOCS,
                json!([entry(
                    "ARCH.md",
                    "100644",
                    "blob",
                    ARCH_ID,
                    Some(ARCH.len())
                )]),
            ),
        ),
        (
            format!("/git/blobs/{README_ID}"),
            200,
            blob(README_ID, README),
        ),
        (format!("/git/blobs/{ARCH_ID}"), 200, blob(ARCH_ID, ARCH)),
    ]
}

struct Env(PathBuf);
impl Env {
    fn new(tag: &str, content: Value) -> Self {
        let dir =
            std::env::temp_dir().join(format!("portfolio-extract-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut config = json!({
            "scope_id": "s", "grant_revision": "1", "token_env": "PI_TEST_TOKEN",
            "allowed_owners": ["acme"], "repository_ids": [7],
            "repositories": {"acme/tool": 7},
        });
        if !content.is_null() {
            config["content"] = content;
        }
        std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
        let env = Self(dir);
        env.serve(world());
        env
    }
    fn serve(&self, routes: Vec<(String, u16, Value)>) {
        let mut cases = String::new();
        for (index, (suffix, status, body)) in routes.iter().enumerate() {
            let file = self.0.join(format!("route{index}"));
            std::fs::write(&file, format!("HTTP/1.1 {status} X\r\n\r\n{body}")).unwrap();
            cases += &format!("  '{API}{suffix}') cat '{}' ;;\n", file.display());
        }
        let script = format!(
            "#!/bin/sh\ncat > '{d}/stdin'\nurl=$(sed -n 's/^url = \"\\(.*\\)\"$/\\1/p' '{d}/stdin')\necho \"$url\" >> '{d}/urls'\ncase \"$url\" in\n{cases}  *) exit 22 ;;\nesac\n",
            d = self.0.display()
        );
        let path = self.0.join("curl");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn run(&self) -> (i32, Value, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
            .arg("extract")
            .args([self.0.join("config.json"), self.0.join("extraction.json")])
            .env("PORTFOLIO_CURL", self.0.join("curl"))
            .env("PI_TEST_TOKEN", TOKEN)
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        let report = serde_json::from_str(&stdout).unwrap_or(Value::Null);
        (
            out.status.code().unwrap(),
            report,
            String::from_utf8(out.stderr).unwrap(),
        )
    }
    fn extraction(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.0.join("extraction.json")).unwrap()).unwrap()
    }
    fn urls(&self) -> String {
        std::fs::read_to_string(self.0.join("urls")).unwrap_or_default()
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn content(paths: &[&str]) -> Value {
    json!({"acme/tool": {"branch": "main", "paths": paths, "max_files": 4, "max_bytes_per_file": 4096}})
}

#[test]
fn extract_writes_the_file_publish_reads_and_pins_the_commit() {
    let env = Env::new("flow", content(&["README.md", "docs/ARCH.md"]));
    let (code, report, err) = env.run();
    assert_eq!(
        (code, report["complete"].clone()),
        (0, json!(true)),
        "{err}"
    );
    assert_eq!(report["pinned_commits"]["acme/tool"], COMMIT);
    assert_eq!(
        (
            report["schema_version"].clone(),
            report["candidates"].clone()
        ),
        (json!(2), json!(2))
    );
    let ex = env.extraction();
    let keys: Vec<_> = ex.as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        keys,
        ["candidates", "gaps", "retrieved_at", "schema_version"]
    );
    assert_eq!(ex["schema_version"], 2);
    let ids: Vec<_> = ex["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["contract"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        ids,
        [
            "docs-capabilities/1/7/docs.read",
            "docs-capabilities/1/7/docs.write"
        ]
    );
    assert_eq!(ex["candidates"][0]["evidence"]["commit"], COMMIT);
    assert!(ex["gaps"].as_array().unwrap().is_empty());
    let all = env.urls();
    assert!(!all.contains("recursive") && !all.contains("/contents") && !all.contains("raw."));
    assert!(!std::fs::read_to_string(env.0.join("extraction.json"))
        .unwrap()
        .contains(TOKEN));
}
#[test]
fn rerun_is_deterministic_apart_from_the_read_time() {
    let env = Env::new("repeat", content(&["README.md", "docs/ARCH.md"]));
    env.run();
    let mut first = env.extraction();
    env.run();
    let mut second = env.extraction();
    first["retrieved_at"] = Value::Null;
    second["retrieved_at"] = Value::Null;
    assert_eq!(first, second);
}
#[test]
fn absent_files_are_listed_gaps_not_failure() {
    let env = Env::new("missing", content(&["README.md", "docs/NOPE.md"]));
    let (code, report, _) = env.run();
    assert_eq!(
        (code, report["candidates"].clone(), report["gaps"].clone()),
        (0, json!(1), json!(1))
    );
    assert_eq!(env.extraction()["gaps"][0][1]["kind"], "missing");
}
#[test]
fn denied_repository_exits_two_and_still_writes_the_gap() {
    let env = Env::new("denied", content(&["README.md"]));
    let mut routes = world();
    routes[0] = ("".into(), 403, json!({}));
    env.serve(routes);
    let (code, report, _) = env.run();
    assert_eq!((code, report["complete"].clone()), (2, json!(false)));
    let ex = env.extraction();
    assert_eq!(
        (
            ex["candidates"].as_array().unwrap().len(),
            ex["gaps"][0][1]["kind"].clone()
        ),
        (0, json!("denied"))
    );
    assert_eq!(
        env.urls().lines().count(),
        1,
        "nothing was read after the denial"
    );
}
#[test]
fn rejected_token_stops_the_run_with_no_output_file() {
    let env = Env::new("rejected", content(&["README.md"]));
    let mut routes = world();
    routes[0] = ("".into(), 401, json!({}));
    env.serve(routes);
    let (code, _, err) = env.run();
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("401"), "{err}");
    assert!(!err.contains(TOKEN));
    assert!(!env.0.join("extraction.json").exists());
    assert!(!env.0.join("extraction.json.partial").exists());
    assert_eq!(env.urls().lines().count(), 1, "no request after the 401");
}
#[test]
fn unavailable_blob_exits_two() {
    let env = Env::new("unavail", content(&["README.md"]));
    let mut routes = world();
    routes[5] = (format!("/git/blobs/{README_ID}"), 500, json!({}));
    env.serve(routes);
    let (code, _, _) = env.run();
    assert_eq!(code, 2);
    assert_eq!(env.extraction()["gaps"][0][1]["kind"], "unavailable");
}
#[test]
fn bad_configuration_fails_with_no_output_file() {
    let cases = [
        ("none", Value::Null),
        (
            "route",
            json!({"acme/other": {"branch": "main", "paths": [], "max_files": 1, "max_bytes_per_file": 1}}),
        ),
        (
            "mixed",
            json!({
                "acme/tool": {"branch": "main", "paths": ["README.md"], "max_files": 4, "max_bytes_per_file": 4096},
                "zz/other": {"branch": "main", "paths": [], "max_files": 1, "max_bytes_per_file": 1},
            }),
        ),
        (
            "branch",
            json!({"acme/tool": {"branch": "../main", "paths": [], "max_files": 1, "max_bytes_per_file": 1}}),
        ),
        (
            "nobound",
            json!({"acme/tool": {"branch": "main", "paths": ["README.md"], "max_files": 4}}),
        ),
        (
            "unknown",
            json!({"acme/tool": {"branch": "main", "paths": [], "max_files": 1, "max_bytes_per_file": 1, "recursive": true}}),
        ),
    ];
    for (tag, config) in cases {
        let env = Env::new(tag, config);
        let (code, _, err) = env.run();
        assert_eq!(code, 1, "{tag}: {err}");
        assert!(!env.0.join("extraction.json").exists(), "{tag}");
        assert!(env.urls().is_empty(), "{tag}: reached the network");
        assert!(!err.contains(TOKEN));
    }
}
#[test]
fn failed_read_after_gap_overflow_still_exits_two() {
    let unsafe_paths: Vec<String> = (0..150).map(|i| format!("../bad{i}")).collect();
    let mut paths: Vec<&str> = unsafe_paths.iter().map(String::as_str).collect();
    paths.push("README.md");
    let env = Env::new("overflow", content(&paths));
    let mut routes = world();
    routes[5] = (format!("/git/blobs/{README_ID}"), 500, json!({}));
    env.serve(routes);
    let (code, report, err) = env.run();
    assert_eq!(
        (code, report["complete"].clone()),
        (2, json!(false)),
        "{err}"
    );
}
#[test]
fn gap_overflow_keeps_later_failures_and_alone_is_not_one() {
    let bad: String = (0..150).map(|i| format!("- `bad id {i}`\n")).collect();
    let readme = format!("## Capabilities\n{bad}");
    const BAD_ID: &str = "9a84ce6f957588925de18296fda11314e754c329";
    for (arch, code) in [(200, 0), (500, 2)] {
        let env = Env::new("overflow-bullets", content(&["README.md", "docs/ARCH.md"]));
        let mut routes = world();
        routes[3].2["tree"][0]["sha"] = json!(BAD_ID);
        routes[3].2["tree"][0]["size"] = json!(readme.len());
        routes[5] = (format!("/git/blobs/{BAD_ID}"), 200, blob(BAD_ID, &readme));
        if arch != 200 {
            routes[6] = (format!("/git/blobs/{ARCH_ID}"), arch, json!({}));
        }
        env.serve(routes);
        let (got, report, err) = env.run();
        assert_eq!(
            (got, report["complete"].clone()),
            (code, json!(code == 0)),
            "{err}"
        );
        let gaps = env.extraction()["gaps"].clone();
        let kinds: Vec<_> = gaps
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g[1]["kind"].clone())
            .collect();
        assert_eq!(kinds.last(), Some(&json!("too_many_gaps")));
        assert_eq!(kinds.contains(&json!("unavailable")), code == 2);
    }
}
