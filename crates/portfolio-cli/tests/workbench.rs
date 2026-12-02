use portfolio_adapters::registry::RegistrySqliteStore;
use portfolio_app::publication::{map, repository_entity_id, Input};
use portfolio_app::registry::{NoAuthority, RegistryAccess};
use portfolio_app::registry_store::RegistryStore;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, ContentFile};
use portfolio_domain::registry::SourceRef;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::process::Command;

const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n";
struct Open;
impl RegistryAccess for Open {
    fn can_read(&self, _: &SourceRef) -> bool {
        true
    }
}
fn record(id: u64) -> SyncRecord {
    let raw = format!(
        r#"{{"id":{id},"name":"r{id}","owner":{{"login":"o"}},"private":true,"archived":false,"fork":false}}"#
    );
    SyncRecord {
        id,
        content_sha256: format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&serde_json::from_str::<Value>(&raw).unwrap()).unwrap()
            )
        ),
        raw_json: raw,
        response_sha256: "r".into(),
        response_url: "https://api.github.com/x".into(),
        retrieved_at: "2026-11-10T10:00:00Z".into(),
    }
}

fn publish(dir: &std::path::Path, complete: bool) -> (std::path::PathBuf, Vec<SourceRef>) {
    let records: Vec<_> = [1, 2].map(record).into();
    let candidates: Vec<_> = [1u64, 2]
        .iter()
        .flat_map(|&i| {
            extract(&ContentFile {
                repository_id: repository_entity_id(i),
                path: format!("docs/r{i}.md"),
                commit: "c1".into(),
                blob_id: format!("b{i}"),
                text: DOC.into(),
            })
            .0
        })
        .collect();
    let env = map(
        None,
        &Input {
            registry_id: "reg",
            scope_id: "scope",
            records: &records,
            sync_complete: complete,
            candidates: &candidates,
            gaps: &[],
            retrieved_at: "2026-11-10T10:00:00Z",
            recorded_at: "2026-11-11T10:00:00Z",
        },
    )
    .unwrap()
    .envelope;
    let db = dir.join(format!("r{complete}.sqlite"));
    RegistrySqliteStore::open(&db)
        .unwrap()
        .publish(&serde_json::to_vec(&env).unwrap(), &Open, &NoAuthority)
        .unwrap();
    (db, env.evidence.iter().map(|e| e.source.clone()).collect())
}
fn build(
    dir: &std::path::Path,
    db: &std::path::Path,
    sources: &[SourceRef],
    name: &str,
) -> (std::process::Output, String) {
    let policy = dir.join(format!("{name}.policy.json"));
    std::fs::write(&policy, serde_json::to_vec(sources).unwrap()).unwrap();
    let out = dir.join(format!("{name}.html"));
    let o = Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args([
            "workbench".as_ref(),
            db.as_os_str(),
            "reg".as_ref(),
            policy.as_os_str(),
            out.as_os_str(),
            "2026-11-12T00:00:00Z".as_ref(),
            "2026-11-12T00:00:00Z".as_ref(),
            "2026-11-01T00:00:00Z".as_ref(),
        ])
        .output()
        .unwrap();
    let page = std::fs::read_to_string(&out).unwrap_or_default();
    (o, page)
}
fn bundle(page: &str) -> Value {
    let open = "<script id=\"data\" type=\"application/json\">";
    let start = page.find(open).unwrap() + open.len();
    let end = page[start..].find("</script>").unwrap() + start;
    serde_json::from_str(&page[start..end]).unwrap()
}

#[test]
fn page_is_self_contained_and_holds_the_query_answers() {
    let dir = std::env::temp_dir().join(format!("wb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (db, sources) = publish(&dir, true);
    let (o, page) = build(&dir, &db, &sources, "all");
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(!page.contains("src=") && !page.contains("http://") && !page.contains("https://"));
    assert!(page.contains("default-src 'none'") && !page.contains("/*BUNDLE*/"));
    // Lets scripts/test_workbench.js drive the real page: WORKBENCH_OUT=/tmp/wb.html cargo test.
    if let Ok(path) = std::env::var("WORKBENCH_OUT") {
        std::fs::write(path, &page).unwrap();
    }
    let b = bundle(&page);
    assert_eq!(b["schema"], "portfolio-workbench-v1");
    assert_eq!(b["projects"].as_array().unwrap().len(), 2);
    assert_eq!(b["details"].as_array().unwrap().len(), 2);
    assert!(!b["duplicates"].as_array().unwrap().is_empty());
    assert_eq!(b["partial"], false);
    // A revoked repository leaves no trace in the page, in any view.
    let kept: Vec<_> = sources
        .iter()
        .filter(|s| s.record_id != "2" && !s.record_id.starts_with("docs/r2.md"))
        .cloned()
        .collect();
    let (_, hidden) = build(&dir, &db, &kept, "kept");
    assert!(!hidden.contains("repo-gh-2") && !hidden.contains("r2.md"));
    assert_eq!(bundle(&hidden)["projects"].as_array().unwrap().len(), 1);
    // Incomplete sync: valid, labelled partial, exit 2.
    let (pdb, psrc) = publish(&dir, false);
    let (o, page) = build(&dir, &pdb, &psrc, "partial");
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(bundle(&page)["partial"], true);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_template_check_refuses_a_missing_or_repeated_marker() {
    use portfolio_app::workbench::render;
    assert!(render("<html></html>", &json!({})).is_err());
    assert!(render("null /*BUNDLE*/ null /*BUNDLE*/", &json!({})).is_err());
    let hostile = render("[null /*BUNDLE*/]", &json!({"x":"</script><b>"})).unwrap();
    assert!(!hostile.contains("</script"));
    // An HTML comment opener followed by a script opener would otherwise put the tokenizer in its
    // double-escaped script state, so the data element never closes.
    let tricky = render("[null /*BUNDLE*/]", &json!({"x":"<!--<script>"})).unwrap();
    assert!(!tricky.contains('<') && !tricky.contains("<!--"));
    let body: serde_json::Value = serde_json::from_str(&tricky).unwrap();
    assert_eq!(
        body[0]["x"], "<!--<script>",
        "escaping round-trips through JSON"
    );
}

#[test]
fn the_page_shows_applicability_and_selection_qualifiers() {
    let page = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../web/workbench/index.html"
    ))
    .unwrap();
    for needle in [
        "c.applicability",
        "c.selection",
        "qualifiers(r, p)",
        "qualifiers(r, e); if (e.stale) r.append(badge(\"stale\")); return r; }), \"Nothing claims to pursue this.\"",
    ] {
        assert!(page.contains(needle), "template renders {needle}");
    }
}
