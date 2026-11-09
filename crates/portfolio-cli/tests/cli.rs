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
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let first = invoke(&["ingest".as_ref(), fixture.as_os_str(), db.as_os_str()]);
    assert_eq!(first["inserted"], true);
    let second = invoke(&["ingest".as_ref(), fixture.as_os_str(), db.as_os_str()]);
    assert_eq!(second["inserted"], false);
    let report = invoke(&["report".as_ref(), db.as_os_str()]);
    assert_eq!(report["projects"].as_array().unwrap().len(), 4);
    assert_eq!(report["recommendations"][0]["verified_duplicate"], false);
    assert_eq!(report["evidence"].as_array().unwrap().len(), 10);
    let context = invoke(&["context".as_ref(), db.as_os_str(), "converge".as_ref()]);
    assert_eq!(context["context"]["project"]["lifecycle"], "unknown");
    assert!(!context["context"]["missing"].as_array().unwrap().is_empty());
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
