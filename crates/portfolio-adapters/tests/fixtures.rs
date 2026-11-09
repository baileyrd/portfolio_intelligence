//! Offline regression checks for the original approved discovery capture.
use portfolio_adapters::read_fixture;
use portfolio_domain::Portfolio;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
static NEXT: AtomicUsize = AtomicUsize::new(0);
fn original() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/portfolio-v1.json")
}
struct Capture {
    root: PathBuf,
    value: Value,
}
impl Capture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "portfolio-fixture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        let value: Value = serde_json::from_slice(&std::fs::read(original()).unwrap()).unwrap();
        let p: Portfolio = serde_json::from_value(value.clone()).unwrap();
        for e in &p.evidence {
            let dest = root.join(&e.artifact);
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            std::fs::copy(original().parent().unwrap().join(&e.artifact), dest).unwrap();
        }
        Self { root, value }
    }
    fn read(&self) -> portfolio_domain::Result<Portfolio> {
        let path = self.root.join("portfolio.json");
        std::fs::write(&path, serde_json::to_vec(&self.value).unwrap()).unwrap();
        read_fixture(&path)
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
#[test]
fn original_capture_has_only_approved_revisions_and_artifacts() {
    let p = read_fixture(&original()).unwrap();
    let repositories = [
        (
            "1347460591",
            "Rusty-Mill/rusty_mill",
            "0f323eced0cc3ff288e817e933fc6b1002fa752e",
            false,
        ),
        (
            "1315457231",
            "Rusty-Mill/rusty-remind-me",
            "39ac16e277d3280d31018f28c93bf33e61e7e652",
            false,
        ),
        (
            "1450457870",
            "baileyrd/Converge-Continuum",
            "dfefa9094d599a2fe4a3e5569557a21408e1df3b",
            true,
        ),
        (
            "1450742704",
            "baileyrd/ledger",
            "78ac10db50a01518edf7827d4c2e2b6f84592510",
            true,
        ),
    ];
    assert_eq!(p.repositories.len(), repositories.len());
    for (id, name, revision, private) in repositories {
        let r = p.repositories.iter().find(|r| r.id == id).unwrap();
        assert_eq!(
            (&*r.full_name, &*r.revision, r.private),
            (name, revision, private)
        );
    }
    let artifacts = [
        (
            "rusty-mill-0",
            "1347460591",
            ".github/scripts/generate_workspace_map.py",
            "sources/rusty-mill-0/source.txt",
            "3eaba0466efba8da2c850b82ef773269fbac51c65eb8b25a6e02528963a504fe",
        ),
        (
            "rusty-mill-1",
            "1347460591",
            "crates/libs/rusty_git/README.md",
            "sources/rusty-mill-1/source.txt",
            "62f635c2efa9eb150ba9d3815155842979e362f4a9ce1b7921ff4105812817fe",
        ),
        (
            "rusty-mill-2",
            "1347460591",
            "crates/libs/protocol/rusty_mcp_server/Cargo.toml",
            "sources/rusty-mill-2/source.txt",
            "41d093989100edd7e04d597e729f81efbc9284eb1716667322574d154be7bf6c",
        ),
        (
            "rusty-mill-3",
            "1347460591",
            "docs/research/CONSOLIDATION-AUDIT.md",
            "sources/rusty-mill-3/source.txt",
            "5e59bb17763bf1da76603b1edb4f8921b8aad3d9c5333a32e4a38a069a22b387",
        ),
        (
            "remindme-0",
            "1315457231",
            "README.md",
            "sources/remindme-0/source.txt",
            "e096e1c6399b901a08ee9a3a1e21734176daf4626a7608a9d593c12880c6cbad",
        ),
        (
            "remindme-1",
            "1315457231",
            "Cargo.toml",
            "sources/remindme-1/source.txt",
            "eafcc74263b837ebcc4dfd2daf16901fcfa7c263039fd2866a219bcb0022e7d5",
        ),
        (
            "converge-0",
            "1450457870",
            "README.md",
            "sources/converge-0/source.txt",
            "05443733bfb7ea1915e3a7e6d7b4374ab2c8945ed261e067e22aada777350e16",
        ),
        (
            "converge-1",
            "1450457870",
            "docs/converge_continuum_architecture_v3.docx",
            "sources/converge-1/document.docx",
            "1f632c8495fc5c75cc33d205f098c51f554b56d74c862bbb75e59beef6edc988",
        ),
        (
            "converge-2",
            "1450457870",
            "docs/converge_continuum_implementation_roadmap_draft.docx",
            "sources/converge-2/document.docx",
            "1d78dcd01b7b5f7ab25ef7d29654feda6dbe24673b6881887419206169fa8a2e",
        ),
        (
            "ledger-0",
            "1450742704",
            "README.md",
            "sources/ledger-0/source.txt",
            "82209b9da72a0b291eda545c5ffee19694b553323102aee850457ca46f995fd2",
        ),
    ];
    assert_eq!(p.evidence.len(), artifacts.len());
    for (id, repository, path, artifact, digest) in artifacts {
        let e = p.evidence.iter().find(|e| e.id == id).unwrap();
        assert_eq!(
            (&*e.repository_id, &*e.path, &*e.artifact, &*e.sha256),
            (repository, path, artifact, digest)
        );
    }
    assert_eq!(p.observations.len(), 5);
    assert_eq!(
        p.evidence
            .iter()
            .filter(|e| e.path.ends_with(".docx"))
            .count(),
        2
    );
}
#[test]
fn every_artifact_rejects_changed_bytes_missing_file_and_forged_text() {
    for i in 0..10 {
        let mut c = Capture::new();
        let artifact = c
            .root
            .join(c.value["evidence"][i]["artifact"].as_str().unwrap());
        let bytes = std::fs::read(&artifact).unwrap();
        let mut altered = bytes.clone();
        altered.push(b'!');
        std::fs::write(&artifact, altered).unwrap();
        assert!(c.read().is_err(), "changed bytes {i}");
        std::fs::remove_file(&artifact).unwrap();
        assert!(c.read().is_err(), "missing artifact {i}");
        std::fs::write(&artifact, bytes).unwrap();
        c.value["evidence"][i]["content"] = json!(format!(
            "{} fabricated",
            c.value["evidence"][i]["content"].as_str().unwrap()
        ));
        assert!(c.read().is_err(), "forged content {i}");
    }
}
#[test]
fn locator_and_reference_mutations_reject() {
    let cases = [
        ("/evidence/0/revision", json!("0".repeat(40))),
        (
            "/evidence/0/url",
            json!("https://github.com/other/repo/blob/main/file"),
        ),
        ("/evidence/0/repository_id", json!("missing")),
        ("/evidence/0/sha256", json!("0".repeat(64))),
        ("/projects/0/evidence_ids/0", json!("missing")),
        ("/project_repositories/0/repository_id", json!("missing")),
        ("/observations/0/evidence_id", json!("missing")),
        ("/observations/0/project_id", json!("missing")),
        ("/observations/0/excerpt", json!("fabricated excerpt")),
        ("/relationships/0/evidence_ids/0", json!("missing")),
    ];
    let mut c = Capture::new();
    for (pointer, value) in cases {
        let saved = c.value.clone();
        *c.value.pointer_mut(pointer).unwrap() = value;
        assert!(c.read().is_err(), "{pointer}");
        c.value = saved;
    }
}
#[test]
fn malformed_schema_rejects_before_artifact_access() {
    let mut c = Capture::new();
    let saved = c.value.clone();
    for (pointer, value) in [
        ("/schema_version", json!(2)),
        ("/schema_version", json!("1")),
        ("/evidence", json!(null)),
        ("/observations/0/status", json!("implemented")),
        ("/projects/0/classification", json!("owner_approved")),
    ] {
        c.value = saved.clone();
        *c.value.pointer_mut(pointer).unwrap() = value;
        assert!(c.read().is_err(), "{pointer}");
    }
    for object in ["", "/evidence/0", "/repositories/0", "/observations/0"] {
        c.value = saved.clone();
        c.value
            .pointer_mut(object)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("credentials".into(), json!("unexpected-field"));
        assert!(c.read().is_err(), "unknown field {object}");
    }
    c.value = saved;
    c.value["evidence"][0]
        .as_object_mut()
        .unwrap()
        .remove("url");
    assert!(c.read().is_err(), "missing required field");
}
#[test]
fn absolute_and_parent_artifact_paths_reject() {
    let mut c = Capture::new();
    for path in [
        original().to_str().unwrap(),
        "../outside",
        "sources/../../outside",
    ] {
        c.value["evidence"][0]["artifact"] = json!(path);
        assert!(c.read().is_err(), "{path}");
    }
}
#[cfg(unix)]
#[test]
fn artifact_symlink_escape_rejects_even_with_matching_bytes_and_digest() {
    let mut c = Capture::new();
    let path = c.root.join("escape");
    // The target is valid, digest-matching original evidence outside this capture.
    let target = original()
        .parent()
        .unwrap()
        .join(c.value["evidence"][0]["artifact"].as_str().unwrap())
        .canonicalize()
        .unwrap();
    std::os::unix::fs::symlink(target, path).unwrap();
    c.value["evidence"][0]["artifact"] = json!("escape");
    let error = c.read().unwrap_err().to_string();
    assert!(error.contains("escapes fixture root"), "{error}");
}
