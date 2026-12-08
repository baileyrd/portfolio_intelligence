//! `code-bundle-live` through the real binary with a stand-in `curl` that answers by URL:
//! recorded responses only, no network (#1742, D159).
#![cfg(unix)]
use serde_json::{json, Value};
use std::{os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

const TOKEN: &str = "synthetic-secret-token";
const COMMIT: &str = "cccccccccccccccccccccccccccccccccccccccc";
const ROOT: &str = "dddddddddddddddddddddddddddddddddddddddd";
const SRC: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const OTHER: &str = "ffffffffffffffffffffffffffffffffffffffff";
const A: &str = "pub fn a() {}\n";
const A_ID: &str = "82a3da18326fabb51616b411a6b943ffef90da1a";
const B: &str = "pub fn b() { a(); }\n";
const B_ID: &str = "382ee00716c138fe265b35b0b72605e73d657267";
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
fn entry(name: &str, mode: &str, kind: &str, sha: &str, size: Option<usize>) -> Value {
    let mut e = json!({"path": name, "mode": mode, "type": kind, "sha": sha});
    if let Some(size) = size {
        e["size"] = json!(size);
    }
    e
}
fn tree(sha: &str, entries: Vec<Value>) -> Value {
    json!({"sha": sha, "truncated": false, "tree": entries})
}
fn blob(id: &str, text: &str) -> Value {
    json!({"sha": id, "encoding": "base64", "size": text.len(), "content": b64(text.as_bytes())})
}
/// Root: src/ and target/ and README.md; src/: lib.rs, main.rs, and an oversized big.rs.
fn world(big: bool) -> Vec<(String, u16, Value)> {
    let mut src = vec![
        entry("lib.rs", "100644", "blob", A_ID, Some(A.len())),
        entry("main.rs", "100644", "blob", B_ID, Some(B.len())),
    ];
    if big {
        src.push(entry("big.rs", "100644", "blob", OTHER, Some(300_000)));
    }
    vec![
        (
            "".into(),
            200,
            json!({"id": 7, "owner": {"login": "acme"}, "name": "tool"}),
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
                vec![
                    entry("README.md", "100644", "blob", OTHER, Some(3)),
                    entry("src", "040000", "tree", SRC, None),
                    entry("target", "040000", "tree", OTHER, None),
                ],
            ),
        ),
        (format!("/git/trees/{SRC}"), 200, tree(SRC, src)),
        (format!("/git/blobs/{A_ID}"), 200, blob(A_ID, A)),
        (format!("/git/blobs/{B_ID}"), 200, blob(B_ID, B)),
    ]
}

struct Env(PathBuf);
impl Env {
    fn new(tag: &str, source_bundle: Value, routes: Vec<(String, u16, Value)>) -> Self {
        let dir = std::env::temp_dir().join(format!("portfolio-cbl-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut config = json!({
            "scope_id": "s", "grant_revision": "1", "token_env": "PI_TEST_TOKEN",
            "allowed_owners": ["acme"], "repository_ids": [7],
            "repositories": {"acme/tool": 7},
        });
        if !source_bundle.is_null() {
            config["source_bundle"] = source_bundle;
        }
        std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
        let env = Self(dir);
        env.serve(routes);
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
    fn p(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn cli(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
            .args(args)
            .env("PORTFOLIO_CURL", self.p("curl"))
            .env("PI_TEST_TOKEN", TOKEN)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }
    fn live(&self, id: &str, commit: &str, output: &str) -> (i32, String, String) {
        let config = self.p("config.json");
        let output = self.p(output);
        self.cli(&[
            "code-bundle-live",
            config.to_str().unwrap(),
            id,
            commit,
            output.to_str().unwrap(),
        ])
    }
    fn urls(&self) -> Vec<String> {
        std::fs::read_to_string(self.p("urls"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim_start_matches("https://api.github.com").to_owned())
            .collect()
    }
}
fn good() -> Value {
    json!({"acme/tool": {"max_list_calls": 10, "max_files": 50, "max_requests": 40}})
}
fn no_token(env: &Env, outputs: &[&str]) {
    for text in outputs {
        assert!(!text.contains(TOKEN), "token leaked: {text}");
    }
    assert!(!std::fs::read_to_string(env.p("urls"))
        .unwrap_or_default()
        .contains(TOKEN));
}

#[test]
fn writes_a_complete_bundle_that_the_graph_build_accepts() {
    let env = Env::new("ok", good(), world(false));
    let (code, stdout, stderr) = env.live("7", COMMIT, "bundle.json");
    assert_eq!(code, 0, "{stdout} {stderr}");
    let report: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        (report["files"].clone(), report["skipped"].clone()),
        (json!(2), json!([]))
    );
    assert_eq!(report["commit"], COMMIT);
    let bundle: Value =
        serde_json::from_slice(&std::fs::read(env.p("bundle.json")).unwrap()).unwrap();
    assert_eq!(bundle["contract"], "portfolio-source-bundle-v1");
    assert_eq!(bundle["repository_id"], "7");
    let paths: Vec<_> = bundle["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].clone())
        .collect();
    assert_eq!(paths, [json!("src/lib.rs"), json!("src/main.rs")]);
    // `target` and README.md are never fetched or listed; only the documented endpoints are used.
    let urls = env.urls();
    assert_eq!(urls.len() as u64, report["requests"].as_u64().unwrap());
    assert!(urls
        .iter()
        .all(|u| !u.contains(&format!("/git/trees/{OTHER}"))));
    let all = urls.join(" ");
    assert!(!all.contains("recursive") && !all.contains("/contents") && !all.contains("raw."));
    no_token(
        &env,
        &[
            &stdout,
            &stderr,
            &String::from_utf8_lossy(&std::fs::read(env.p("bundle.json")).unwrap()),
        ],
    );

    let graph = env.p("graph.json");
    let (code, _, err) = env.cli(&[
        "code-graph-build",
        env.p("bundle.json").to_str().unwrap(),
        graph.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{err}");
}

#[test]
fn an_oversized_file_is_listed_as_skipped_and_the_exit_is_two() {
    let env = Env::new("skip", good(), world(true));
    let (code, stdout, _) = env.live("7", COMMIT, "bundle.json");
    assert_eq!(code, 2);
    let report: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        report["skipped"],
        json!([{"path": "src/big.rs", "why": "over the size bound"}])
    );
    let bundle: Value =
        serde_json::from_slice(&std::fs::read(env.p("bundle.json")).unwrap()).unwrap();
    assert_eq!(bundle["skipped"], report["skipped"]);
    assert!(
        !env.urls().iter().any(|u| u.contains(OTHER)),
        "the oversized blob is never fetched"
    );
}

#[test]
fn a_spent_request_budget_aborts_and_writes_nothing() {
    let tight = json!({"acme/tool": {"max_list_calls": 10, "max_files": 50, "max_requests": 4}});
    let env = Env::new("budget", tight, world(false));
    let (code, stdout, stderr) = env.live("7", COMMIT, "bundle.json");
    assert_eq!(code, 1, "{stdout}");
    assert!(stderr.contains("request budget"), "{stderr}");
    assert!(!env.p("bundle.json").exists());
    assert_eq!(env.urls().len(), 4, "nothing past the budget reached curl");
    no_token(&env, &[&stdout, &stderr]);
}

#[test]
fn the_budget_boundary_is_exact_and_a_refusal_keeps_an_existing_output() {
    let cap =
        |n: u64| json!({"acme/tool": {"max_list_calls": 10, "max_files": 50, "max_requests": n}});
    let probe = Env::new("edge-probe", good(), world(false));
    let (code, stdout, stderr) = probe.live("7", COMMIT, "bundle.json");
    assert_eq!(code, 0, "{stdout} {stderr}");
    let n = serde_json::from_str::<Value>(&stdout).unwrap()["requests"]
        .as_u64()
        .unwrap();
    assert!(n > 1);

    // A cap equal to the exact request count succeeds with the same responses.
    let exact = Env::new("edge-exact", cap(n), world(false));
    let (code, stdout, stderr) = exact.live("7", COMMIT, "bundle.json");
    assert_eq!(code, 0, "{stdout} {stderr}");
    assert_eq!(exact.urls().len() as u64, n);

    // One lower: exit 1, exactly the allowed attempts, and the existing file is untouched.
    let low = Env::new("edge-low", cap(n - 1), world(false));
    let previous = b"{\"previous\": true}\n";
    std::fs::write(low.p("bundle.json"), previous).unwrap();
    let (code, stdout, stderr) = low.live("7", COMMIT, "bundle.json");
    assert_eq!(code, 1, "{stdout}");
    assert!(stderr.contains("request budget"), "{stderr}");
    assert_eq!(low.urls().len() as u64, n - 1);
    assert_eq!(std::fs::read(low.p("bundle.json")).unwrap(), previous);
}

#[test]
fn a_rejected_token_aborts_and_writes_nothing() {
    let mut routes = world(false);
    routes[1] = (
        format!("/git/commits/{COMMIT}"),
        401,
        json!({"message": "Bad credentials"}),
    );
    let env = Env::new("401", good(), routes);
    let (code, stdout, stderr) = env.live("7", COMMIT, "bundle.json");
    assert_eq!(code, 1);
    assert!(!env.p("bundle.json").exists());
    no_token(&env, &[&stdout, &stderr]);
}

#[test]
fn config_errors_exit_before_any_request() {
    let cases: Vec<(&str, Value, &str, &str, &str)> = vec![
        ("missing", Value::Null, "7", COMMIT, "bundle.json"),
        ("unmapped", good(), "9", COMMIT, "bundle.json"),
        ("name", good(), "acme/tool", COMMIT, "bundle.json"),
        ("branch", good(), "7", "main", "bundle.json"),
        ("short", good(), "7", "abc123", "bundle.json"),
        (
            "upper",
            good(),
            "7",
            "CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC",
            "bundle.json",
        ),
        ("same-file", good(), "7", COMMIT, "config.json"),
    ];
    for (tag, section, id, commit, output) in cases {
        let env = Env::new(tag, section, world(false));
        let before = std::fs::read(env.p("config.json")).unwrap();
        let (code, stdout, stderr) = env.live(id, commit, output);
        assert_eq!(code, 1, "{tag}: {stdout} {stderr}");
        assert!(env.urls().is_empty(), "{tag}: a request was made");
        assert_eq!(
            std::fs::read(env.p("config.json")).unwrap(),
            before,
            "{tag}: config was changed"
        );
        no_token(&env, &[&stdout, &stderr]);
    }
}

#[test]
fn a_walk_bound_lower_than_the_tree_reports_unvisited_directories() {
    let low = json!({"acme/tool": {"max_list_calls": 1, "max_files": 50, "max_requests": 40}});
    let env = Env::new("walk", low, world(false));
    let (code, stdout, _) = env.live("7", COMMIT, "bundle.json");
    assert_eq!(code, 2);
    let report: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        report["skipped"],
        json!([{"path": "src", "why": "directory not listed: list-call cap"}])
    );
}
