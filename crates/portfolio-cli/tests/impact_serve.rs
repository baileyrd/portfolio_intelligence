//! #1719 slice 3: a real stdio session of `impact-serve` (offline, no token).
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn policy(repos: &[&str]) -> Value {
    json!({"contract":"portfolio-read-policy-v2","sources":[],"impact_repositories":repos})
}

#[test]
fn real_stdio_session_answers_and_rechecks_the_grant_on_every_call() {
    let d = std::env::temp_dir().join(format!("impact-serve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let cli = env!("CARGO_BIN_EXE_portfolio-cli");
    let (bundle, graph) = (d.join("bundle.json"), d.join("code.json"));
    let src = root().join("fixtures/code/mini");
    for args in [
        vec!["code-bundle", p(&src), "mini", "c1", p(&bundle)],
        vec![
            "code-graph-build",
            p(&bundle),
            p(&graph),
            "--now",
            "2026-12-07T00:00:00Z",
        ],
    ] {
        assert!(Command::new(cli).args(args).status().unwrap().success());
    }
    let config = d.join("config.json");
    std::fs::write(
        &config,
        json!({"contract":"portfolio-impact-config-v1","code_graphs":["code.json"]}).to_string(),
    )
    .unwrap();
    let pol = d.join("policy.json");
    std::fs::write(&pol, policy(&["mini"]).to_string()).unwrap();

    let mut child = Command::new(cli)
        .args(["impact-serve", p(&config), p(&pol)])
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
    let call = |id: u64, name: &str, args: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});

    let init = rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}));
    assert_eq!(
        init["result"]["serverInfo"]["name"],
        "portfolio-intelligence-impact"
    );
    let tools = rpc(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["impact", "callers", "change_impact"]);

    let ci = rpc(call(
        3,
        "change_impact",
        json!({"repository_id":"mini","paths":["crates/mini-core/src/util.rs"]}),
    ));
    assert_eq!(ci["result"]["isError"], false);
    assert!(!ci["result"]["structuredContent"]["code"]["affected"]
        .as_array()
        .unwrap()
        .is_empty());

    // Bad arguments are tool errors, and the session survives.
    let bad = rpc(call(
        4,
        "change_impact",
        json!({"repository_id":"mini","paths":[],"surprise":1}),
    ));
    assert_eq!(bad["result"]["isError"], true);

    // Revoke the grant mid-session: the next call must look like an unknown repository.
    std::fs::write(&pol, policy(&[]).to_string()).unwrap();
    let hidden = rpc(call(
        5,
        "change_impact",
        json!({"repository_id":"mini","paths":["x.rs"]}),
    ));
    assert!(!hidden.to_string().contains("mini_core"));
    let ghost = rpc(call(
        6,
        "change_impact",
        json!({"repository_id":"ghost","paths":["x.rs"]}),
    ));
    assert_eq!(
        hidden["result"],
        ghost["result"]
            .to_string()
            .replace("ghost", "mini")
            .parse::<Value>()
            .unwrap()
    );
    drop(stdin);
    assert!(child.wait().unwrap().success());
}
