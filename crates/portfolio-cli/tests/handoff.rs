use portfolio_domain::content::{extract, Candidate, ContentFile};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const A: &str = "docs-capabilities/1/repo-a/gw";
const B: &str = "docs-capabilities/1/repo-b/rt";

fn caps(repo: &str, id: &str) -> Vec<Candidate> {
    extract(&ContentFile {
        repository_id: repo.into(),
        path: "README.md".into(),
        commit: "c1".into(),
        blob_id: "b".into(),
        text: format!("## Capabilities\n- `{id}`: Routes incoming HTTP requests to services\n"),
    })
    .0
}
fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pi-handoff-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn write(d: &Path, name: &str, v: &Value) -> String {
    let p = d.join(name);
    std::fs::write(&p, serde_json::to_vec(v).unwrap()).unwrap();
    p.to_string_lossy().into()
}
struct Setup {
    d: PathBuf,
    candidates: String,
    facts: String,
    decisions: String,
}
fn setup(tag: &str, decisions: Value) -> Setup {
    let d = dir(tag);
    let mut all = caps("repo-a", "gw");
    all.extend(caps("repo-b", "rt"));
    Setup {
        candidates: write(&d, "c.json", &serde_json::to_value(all).unwrap()),
        facts: write(&d, "f.json", &json!([])),
        decisions: write(&d, "d.json", &decisions),
        d,
    }
}
fn policy(s: &Setup, name: &str, repos: &[&str]) -> String {
    write(&s.d, name, &json!({ "repositories": repos }))
}
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args(args)
        .output()
        .unwrap()
}
fn pair_args<'a>(cmd: &'a str, s: &'a Setup, policy: &'a str) -> Vec<&'a str> {
    vec![cmd, &s.candidates, &s.facts, &s.decisions, policy, A, B]
}
fn json_of(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap()
}

#[test]
fn recommend_prints_advice_and_denied_equals_unknown() {
    let s = setup("rec", json!([]));
    let all = policy(&s, "all.json", &["repo-a", "repo-b"]);
    let out = cli(&pair_args("recommend", &s, &all));
    assert_eq!(out.status.code(), Some(0));
    let v = json_of(&out);
    assert_eq!(v["status"], "advisory");
    assert!(v["notice"].as_str().unwrap().starts_with("Advisory only"));

    let hidden = policy(&s, "hidden.json", &["repo-a"]);
    let denied = cli(&pair_args("recommend", &s, &hidden));
    let mut unknown_args = pair_args("recommend", &s, &all);
    unknown_args[6] = "docs-capabilities/1/repo-b/nope";
    let unknown = cli(&unknown_args);
    assert_eq!(denied.status.code(), Some(2));
    assert_eq!(denied.stdout, unknown.stdout);
    assert_eq!(json_of(&denied), json!({"schema_version":1,"found":false}));
}

#[test]
fn propose_stores_once_and_reads_back_only_while_granted() {
    let s = setup("prop", json!([]));
    let all = policy(&s, "all.json", &["repo-a", "repo-b"]);
    let db = s.d.join("handoff.sqlite").to_string_lossy().into_owned();
    let mut args = pair_args("propose", &s, &all);
    args.extend(["mill-board", &db]);

    let first = cli(&args);
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    let v = json_of(&first);
    assert_eq!(v["kind"], "proposal");
    assert_eq!(v["stored"], true);
    assert!(v["record"]["authorization"]
        .as_str()
        .unwrap()
        .starts_with("Not authorized"));
    assert_eq!(json_of(&cli(&args))["stored"], false, "idempotent");

    let listed = json_of(&cli(&["proposals", &db, &all]));
    assert_eq!(listed["records"].as_array().unwrap().len(), 1);
    assert_eq!(listed["records"][0]["record"]["id"], v["record"]["id"]);

    // Grant narrowed: the record disappears without an id or a count.
    let narrow = policy(&s, "narrow.json", &["repo-a"]);
    let hidden = cli(&["proposals", &db, &narrow]);
    assert_eq!(json_of(&hidden), json!({"schema_version":1,"records":[]}));
}

#[test]
fn a_refusal_is_kept_as_evidence_and_exits_2() {
    let decided = json!([{"id":"D1","repositories":["repo-a","repo-b"],"text":"keep both","stance":"retain","source":"x"}]);
    let s = setup("refuse", decided);
    let all = policy(&s, "all.json", &["repo-a", "repo-b"]);
    let db = s.d.join("handoff.sqlite").to_string_lossy().into_owned();
    let mut args = pair_args("propose", &s, &all);
    args.extend(["mill-board", &db]);
    let out = cli(&args);
    assert_eq!(out.status.code(), Some(2));
    let v = json_of(&out);
    assert_eq!(v["kind"], "refusal");
    assert_eq!(v["record"]["reason"], "already_decided");
    assert_eq!(v["record"]["dossier_sha256"].as_str().unwrap().len(), 64);
    let listed = json_of(&cli(&["proposals", &db, &all]));
    assert_eq!(listed["records"][0]["kind"], "refusal");
}

#[test]
fn hidden_pair_writes_nothing_and_foreign_files_are_refused() {
    let s = setup("foreign", json!([]));
    let hidden = policy(&s, "hidden.json", &["repo-a"]);
    let db = s.d.join("handoff.sqlite").to_string_lossy().into_owned();
    let mut args = pair_args("propose", &s, &hidden);
    args.extend(["mill-board", &db]);
    assert_eq!(cli(&args).status.code(), Some(2));
    assert!(
        !PathBuf::from(&db).exists(),
        "no database for a hidden pair"
    );

    // A foreign SQLite file is refused unchanged.
    let all = policy(&s, "all.json", &["repo-a", "repo-b"]);
    let foreign = s.d.join("other.sqlite");
    write_foreign(&foreign);
    let before = std::fs::read(&foreign).unwrap();
    let mut args = pair_args("propose", &s, &all);
    let f = foreign.to_string_lossy().into_owned();
    args.extend(["mill-board", &f]);
    assert_eq!(cli(&args).status.code(), Some(1));
    assert_eq!(std::fs::read(&foreign).unwrap(), before);
}

/// A file that is not a handoff history: arbitrary bytes are not SQLite and must be refused too.
fn write_foreign(path: &Path) {
    std::fs::write(path, b"not a handoff history").unwrap();
}
