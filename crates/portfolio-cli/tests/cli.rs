use std::process::Command;
#[test]
fn bad_usage_exits_without_success_json() {
    let r = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .arg("ingest")
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(r.stdout.is_empty());
    assert!(String::from_utf8_lossy(&r.stderr).contains("invalid arguments"));
}

#[test]
fn full_cli_flow_persists_and_reports_without_mutating_sources() {
    let temp = std::env::temp_dir().join(format!("portfolio-cli-e2e-{}", std::process::id()));
    std::fs::create_dir(&temp).unwrap();
    let db = temp.join("db.sqlite");
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/portfolio-v1.json");
    let fixture_bytes = std::fs::read(&fixture).unwrap();
    let source: serde_json::Value = serde_json::from_slice(&fixture_bytes).unwrap();
    let artifacts: Vec<_> = source["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let path = fixture
                .parent()
                .unwrap()
                .join(e["artifact"].as_str().unwrap());
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    let invoke = |args: &[&std::ffi::OsStr]| {
        let out = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stderr.is_empty());
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let first = invoke(&["ingest".as_ref(), fixture.as_os_str(), db.as_os_str()]);
    assert_eq!(first["inserted"], true);
    let second = invoke(&["ingest".as_ref(), fixture.as_os_str(), db.as_os_str()]);
    assert_eq!(second["inserted"], false);
    assert_eq!(first["repositories"], 4);
    assert_eq!(second["repositories"], 4);
    let database_bytes = std::fs::read(&db).unwrap();
    let report = invoke(&["report".as_ref(), db.as_os_str()]);
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["captured_at"], source["captured_at"]);
    assert!(report["source"]
        .as_str()
        .unwrap()
        .contains("not live synchronization"));
    assert_eq!(report["projects"].as_array().unwrap().len(), 4);
    assert_eq!(report["repositories"].as_array().unwrap().len(), 4);
    assert_eq!(report["observations"].as_array().unwrap().len(), 5);
    for field in ["projects", "repositories", "observations", "relationships"] {
        assert_eq!(report[field], source[field], "preserve {field}");
    }
    assert_eq!(report["evidence"].as_array().unwrap().len(), 10);
    for evidence in report["evidence"].as_array().unwrap() {
        let original = source["evidence"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == evidence["id"])
            .unwrap();
        for field in ["url", "revision", "sha256", "retrieved_at"] {
            assert_eq!(
                evidence[field], original[field],
                "preserve evidence {field}"
            );
        }
    }
    let observations = report["observations"].as_array().unwrap();
    for (id, status, evidence) in [
        ("mill-cargo", "observed", "rusty-mill-0"),
        ("converge-cargo", "planned", "converge-2"),
    ] {
        let observation = observations.iter().find(|o| o["id"] == id).unwrap();
        assert_eq!(observation["status"], status);
        assert_eq!(observation["evidence_id"], evidence);
        assert_eq!(observation["classification"], "inferred");
    }
    assert_eq!(report["recommendations"].as_array().unwrap().len(), 1);
    let recommendation = &report["recommendations"][0];
    assert_eq!(recommendation["capability"], "cargo-dependency-inventory");
    assert_eq!(
        recommendation["projects"],
        serde_json::json!(["converge", "rusty-mill"])
    );
    assert_eq!(
        recommendation["evidence_ids"],
        serde_json::json!(["rusty-mill-0", "converge-2"])
    );
    assert_eq!(recommendation["verified_duplicate"], false);
    assert_eq!(recommendation["confidence"], "moderate");
    assert!(recommendation["confidence_reason"]
        .as_str()
        .unwrap()
        .contains("only a documented plan"));
    assert!(recommendation["rationale"]
        .as_str()
        .unwrap()
        .contains("not a canonical decision"));
    for field in ["tradeoffs", "possible_loss"] {
        assert!(!recommendation[field].as_str().unwrap().is_empty());
    }

    // Separate CLI processes reopen the snapshot and preserve every project's associations.
    for project in source["projects"].as_array().unwrap() {
        let id = project["id"].as_str().unwrap();
        let context = invoke(&["context".as_ref(), db.as_os_str(), id.as_ref()]);
        assert_eq!(context["schema_version"], 1);
        assert_eq!(context["captured_at"], source["captured_at"]);
        let summary = &context["context"];
        assert_eq!(summary["project"], *project);
        assert_eq!(summary["project"]["lifecycle"], "unknown");
        let repository_ids: Vec<_> = source["project_repositories"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|link| link["project_id"] == id)
            .map(|link| &link["repository_id"])
            .collect();
        let expected_repositories: Vec<_> = source["repositories"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|repository| repository_ids.contains(&&repository["id"]))
            .collect();
        assert_eq!(
            summary["repositories"],
            serde_json::json!(expected_repositories)
        );
        let capabilities: Vec<_> = observations
            .iter()
            .filter(|o| o["project_id"] == id)
            .collect();
        assert_eq!(summary["capabilities"], serde_json::json!(capabilities));
        let relationships: Vec<_> = source["relationships"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["from"] == id || r["to"] == id)
            .collect();
        assert_eq!(summary["relationships"], serde_json::json!(relationships));
        let missing = summary["missing"].as_array().unwrap();
        assert!(missing
            .iter()
            .any(|m| m.as_str().unwrap().contains("pushed_at is metadata only")));
        assert!(missing.iter().any(|m| m
            .as_str()
            .unwrap()
            .contains("Completed work, blockers, unfinished work and owner decisions")));
        if id == "converge" {
            let documented: serde_json::Value =
                serde_json::from_slice(include_bytes!("../../../docs/demo-context.json")).unwrap();
            assert_eq!(
                context, documented,
                "published resumption example must match CLI"
            );
        }
    }
    let documented: serde_json::Value =
        serde_json::from_slice(include_bytes!("../../../docs/demo-report.json")).unwrap();
    assert_eq!(report, documented, "published report must match CLI");
    let unknown = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "context".as_ref(),
            db.as_os_str(),
            "missing-project".as_ref(),
        ])
        .output()
        .unwrap();
    assert!(!unknown.status.success());
    assert!(unknown.stdout.is_empty());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown project"));
    assert_eq!(invoke(&["report".as_ref(), db.as_os_str()]), report);
    assert_eq!(
        std::fs::read(&db).unwrap(),
        database_bytes,
        "queries preserve snapshot bytes"
    );
    assert_eq!(std::fs::read(&fixture).unwrap(), fixture_bytes);
    for (path, bytes) in artifacts {
        assert_eq!(
            std::fs::read(&path).unwrap(),
            bytes,
            "source {}",
            path.display()
        );
    }
    std::fs::remove_dir_all(temp).unwrap();
}

#[test]
fn query_of_missing_database_does_not_create_it() {
    let path = std::env::temp_dir().join(format!("portfolio-absent-{}", std::process::id()));
    assert!(!path.exists());
    let out = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .arg("report")
        .arg(&path)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(!path.exists());
}
