use std::path::Path;
use std::process::Command;

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/continuity")
        .join(name)
}

fn run(input: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .arg("resume")
        .arg(input)
        .output()
        .unwrap()
}

fn json(bytes: &[u8]) -> serde_json::Value {
    serde_json::from_slice(bytes).unwrap()
}

#[test]
fn golden_contexts_match() {
    for n in ["dormant", "conflict", "unavailable", "links"] {
        let out = run(&fixture(&format!("{n}.input.json")));
        assert!(out.status.success(), "{n}");
        let golden = json(&std::fs::read(fixture(&format!("{n}.golden.json"))).unwrap());
        assert_eq!(json(&out.stdout), golden, "{n}");
    }
}

#[test]
fn dormant_but_not_abandoned_keeps_cited_intent() {
    let v = json(&run(&fixture("dormant.input.json")).stdout);
    assert_eq!(v["dormancy"], "dormant_with_open_intent");
    assert_eq!(v["last_push"], "2026-10-20T00:00:00Z");
    let next = &v["fields"]["next_action"]["items"][0];
    assert_eq!(
        next["sources"].as_array().unwrap().len(),
        2,
        "same text from two sources merges citations"
    );
    assert_eq!(
        v["fields"]["last_meaningful_activity"]["items"][0]["stale"],
        true
    );
}

#[test]
fn conflicting_evidence_is_shown_not_resolved_and_missing_is_not_invented() {
    let v = json(&run(&fixture("conflict.input.json")).stdout);
    assert_eq!(v["fields"]["purpose"]["state"], "conflicting");
    assert_eq!(v["fields"]["purpose"]["items"].as_array().unwrap().len(), 2);
    assert_eq!(v["fields"]["next_action"]["state"], "no_evidence");
    assert_eq!(v["fields"]["blockers"]["state"], "no_evidence");
    assert_eq!(v["dormancy"], "recent");
    assert_eq!(
        v["fields"]["implementation_status"]["items"][0]["stale"],
        true
    );
}

#[test]
fn unavailable_sources_degrade_explicitly() {
    let v = json(&run(&fixture("unavailable.input.json")).stdout);
    assert_eq!(v["fields"]["purpose"]["state"], "known");
    assert_eq!(v["fields"]["blockers"]["state"], "source_unavailable");
    assert_eq!(
        v["fields"]["blockers"]["sources"],
        serde_json::json!(["memory", "board"])
    );
    assert_eq!(v["dormancy"], "unknown");
}

#[test]
fn bad_timestamp_or_input_fails_without_success_json() {
    let dir = std::env::temp_dir().join(format!("resume-bad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut v = json(&std::fs::read(fixture("dormant.input.json")).unwrap());
    v["as_of"] = "yesterday".into();
    let bad = dir.join("bad.json");
    std::fs::write(&bad, serde_json::to_vec(&v).unwrap()).unwrap();
    let out = run(&bad);
    assert!(!out.status.success() && out.stdout.is_empty());
    std::fs::write(&bad, b"{}").unwrap();
    let out = run(&bad);
    assert!(!out.status.success() && out.stdout.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Old activity and nothing open: "none on record" only when every source that could hold open intent
/// was read; otherwise the answer is that it was not checked.
#[test]
fn dormant_says_open_intent_was_not_checked_when_a_source_was_unread() {
    let input = |board: &str| {
        serde_json::json!({
            "project_id": "p", "name": "P", "as_of": "2026-11-30T00:00:00Z",
            "stale_after_days": 90, "dormant_after_days": 60,
            "sources": {"registry": "available", "activity": "available", "knowledge": "available",
                        "memory": "available", "board": board},
            "last_push": null,
            "observations": [{"field": "last_meaningful_activity", "text": "merged", "basis": "inferred",
                "source": {"family": "activity", "locator": "r"}, "observed_at": "2026-01-01T00:00:00Z"}]
        })
    };
    let dir = std::env::temp_dir().join(format!("resume-unchecked-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (board, want) in [
        ("available", "dormant"),
        ("unavailable", "dormant_intent_unchecked"),
    ] {
        let path = dir.join(format!("{board}.json"));
        std::fs::write(&path, serde_json::to_vec(&input(board)).unwrap()).unwrap();
        let out = run(&path);
        assert!(out.status.success(), "{board}");
        assert_eq!(json(&out.stdout)["dormancy"], want, "{board}");
    }
    // Historical-only intent from an unread source: still not checked, never "none on record".
    // All three intent fields hold only historical or uncertain items, so none is `source_unavailable`
    // (a field-state check would say "checked"); the board is still unread.
    let mut hist = input("unavailable");
    for (field, standing) in [
        ("unfinished", "historical"),
        ("blockers", "uncertain"),
        ("next_action", "historical"),
    ] {
        hist["observations"].as_array_mut().unwrap().push(serde_json::json!(
            {"field": field, "text": format!("old {field}"), "basis": "planned", "standing": standing,
             "source": {"family": "memory", "locator": "m"}, "observed_at": "2026-01-01T00:00:00Z"}));
    }
    let path = dir.join("hist.json");
    std::fs::write(&path, serde_json::to_vec(&hist).unwrap()).unwrap();
    let out = run(&path);
    assert!(out.status.success());
    let v = json(&out.stdout);
    for f in ["unfinished", "blockers", "next_action"] {
        assert_eq!(
            v["fields"][f]["state"], "known",
            "{f} must be populated, not unavailable"
        );
    }
    assert_eq!(v["dormancy"], "dormant_intent_unchecked");
    let _ = std::fs::remove_dir_all(&dir);
}
