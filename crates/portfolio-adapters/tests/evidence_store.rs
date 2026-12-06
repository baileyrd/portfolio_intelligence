use portfolio_adapters::{
    development_store::DevelopmentSqliteStore,
    evidence_store::{Appended, EvidenceSqliteStore},
    ledger_export::{parse_export, parse_export_v1, ExportError},
};
use portfolio_domain::ledger::{EvidenceRef, EvidenceSet};
use portfolio_domain::source::{SourceKind, SourceReadError, SourceScope};
use rusqlite::Connection;
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pi-evstore-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn scope() -> SourceScope {
    SourceScope {
        source: SourceKind::Ledger,
        id: "evidence-1".into(),
    }
}
fn exported() -> EvidenceSet {
    parse_export(
        include_bytes!("../../../fixtures/ledger/export.json"),
        &scope(),
    )
    .unwrap()
}

#[test]
fn round_trips_exact_ids_times_digest_scope_and_unknowns() {
    let mut store = EvidenceSqliteStore::open(&dir("rt").join("e.sqlite")).unwrap();
    let set = exported();
    let done = store.append(&set, "g1").unwrap();
    assert_eq!(
        done,
        Appended {
            inserted: 2,
            unchanged: 0
        }
    );
    assert_eq!(store.list("g1", "evidence-1").unwrap(), set.evidence);
    let second = &store.list("g1", "evidence-1").unwrap()[1];
    assert_eq!(second.occurred_at, None);
    assert_eq!(second.sha256, None);
}

#[test]
fn reappending_is_idempotent_and_changed_content_is_refused_all_or_nothing() {
    let mut store = EvidenceSqliteStore::open(&dir("idem").join("e.sqlite")).unwrap();
    let set = exported();
    store.append(&set, "g1").unwrap();
    assert_eq!(
        store.append(&set, "g1").unwrap(),
        Appended {
            inserted: 0,
            unchanged: 2
        }
    );
    let mut changed = set.clone();
    changed.evidence[1].recorded_at = Some("2030-01-01T00:00:00Z".into());
    // The new ref comes first, so it is inserted before the conflict is found.
    changed.evidence.insert(
        0,
        EvidenceRef {
            id: "ev-new".into(),
            occurred_at: None,
            recorded_at: None,
            sha256: None,
            access_scope: None,
        },
    );
    assert_eq!(
        store.append(&changed, "g1"),
        Err(SourceReadError::Unavailable)
    );
    // Rolled back: the row inserted before the conflict is not visible.
    assert_eq!(store.list("g1", "evidence-1").unwrap(), set.evidence);
}

#[test]
fn other_grants_and_scopes_are_invisible() {
    let mut store = EvidenceSqliteStore::open(&dir("grant").join("e.sqlite")).unwrap();
    store.append(&exported(), "g1").unwrap();
    assert!(store.list("g2", "evidence-1").unwrap().is_empty());
    assert!(store.list("g1", "other").unwrap().is_empty());
}

#[test]
fn only_ledger_scoped_sets_are_accepted() {
    let mut store = EvidenceSqliteStore::open(&dir("kind").join("e.sqlite")).unwrap();
    let mut set = exported();
    set.scope.source = SourceKind::GitHub;
    assert_eq!(store.append(&set, "g1"), Err(SourceReadError::Unavailable));
}

#[test]
fn survives_reopen() {
    let path = dir("reopen").join("e.sqlite");
    EvidenceSqliteStore::open(&path)
        .unwrap()
        .append(&exported(), "g1")
        .unwrap();
    let store = EvidenceSqliteStore::open(&path).unwrap();
    assert_eq!(store.list("g1", "evidence-1").unwrap().len(), 2);
}

#[test]
fn refuses_foreign_future_occupied_and_altered_files() {
    let d = dir("guard");
    let dev = d.join("dev.sqlite");
    DevelopmentSqliteStore::open(&dev).unwrap();
    assert!(EvidenceSqliteStore::open(&dev).is_err());

    let occupied = d.join("occupied.sqlite");
    Connection::open(&occupied)
        .unwrap()
        .execute_batch("CREATE TABLE t(x);")
        .unwrap();
    assert!(EvidenceSqliteStore::open(&occupied).is_err());

    let future = d.join("future.sqlite");
    EvidenceSqliteStore::open(&future).unwrap();
    Connection::open(&future)
        .unwrap()
        .pragma_update(None, "user_version", 2)
        .unwrap();
    assert!(EvidenceSqliteStore::open(&future).is_err());

    let altered = d.join("altered.sqlite");
    EvidenceSqliteStore::open(&altered).unwrap();
    Connection::open(&altered)
        .unwrap()
        .execute_batch("CREATE TABLE extra(x);")
        .unwrap();
    assert!(EvidenceSqliteStore::open(&altered).is_err());
}

#[test]
fn published_schema_and_example_agree_with_the_parser() {
    let example = include_bytes!("../../../contracts/v1/examples/ledger-evidence-export.json");
    assert_eq!(parse_export_v1(example, &scope()).unwrap(), exported());
    let schema: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../contracts/v1/ledger-evidence-export.schema.json"
    ))
    .unwrap();
    let keys = |v: &serde_json::Value| -> Vec<String> {
        let mut k: Vec<String> = v["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        k.sort();
        k
    };
    let item = &schema["properties"]["evidence"]["items"];
    let sample = serde_json::to_value(&exported().evidence[0]).unwrap();
    let mut fields: Vec<String> = sample.as_object().unwrap().keys().cloned().collect();
    fields.sort();
    assert_eq!(keys(item), fields);
    assert_eq!(item["required"].as_array().unwrap().len(), fields.len());
}

#[test]
fn versioned_export_refuses_unknown_missing_and_extra_and_keeps_the_old_path() {
    let good = include_str!("../../../contracts/v1/examples/ledger-evidence-export.json");
    let with = |from: &str, to: &str| good.replace(from, to);
    let v1 = |s: &str| parse_export_v1(s.as_bytes(), &scope());
    assert_eq!(
        v1(&with(
            "ledger-evidence-export-v1",
            "ledger-evidence-export-v2"
        )),
        Err(ExportError::UnsupportedVersion)
    );
    assert_eq!(
        v1(&with("\"contract\"", "\"kontract\"")),
        Err(ExportError::Malformed)
    );
    assert_eq!(
        v1(&with("\"evidence\"", "\"extra\":1,\"evidence\"")),
        Err(ExportError::Malformed)
    );
    // The unversioned fixture is not a v1 export, and v1 input is not an unversioned export.
    let old = include_bytes!("../../../fixtures/ledger/export.json");
    assert_eq!(parse_export_v1(old, &scope()), Err(ExportError::Malformed));
    assert_eq!(
        parse_export(good.as_bytes(), &scope()),
        Err(ExportError::Malformed)
    );
    assert!(parse_export(old, &scope()).is_ok());
}

#[test]
fn a_refused_version_stores_nothing() {
    let mut store = EvidenceSqliteStore::open(&dir("ver").join("e.sqlite")).unwrap();
    let bad = include_str!("../../../contracts/v1/examples/ledger-evidence-export.json")
        .replace("export-v1", "export-v9");
    assert!(parse_export_v1(bad.as_bytes(), &scope()).is_err());
    assert!(store.list("g1", "evidence-1").unwrap().is_empty());
    store.append(&exported(), "g1").unwrap();
}

#[test]
fn versioned_export_requires_every_nullable_field_to_be_present() {
    let good: serde_json::Value = serde_json::from_str(include_str!(
        "../../../contracts/v1/examples/ledger-evidence-export.json"
    ))
    .unwrap();
    let without = |path: &[&str]| {
        let mut v = good.clone();
        let mut node = &mut v;
        for key in &path[..path.len() - 1] {
            node = if let Ok(i) = key.parse::<usize>() {
                &mut node[i]
            } else {
                &mut node[*key]
            };
        }
        node.as_object_mut().unwrap().remove(path[path.len() - 1]);
        v.to_string()
    };
    for path in [
        vec!["exported_at"],
        vec!["evidence", "0", "occurred_at"],
        vec!["evidence", "0", "recorded_at"],
        vec!["evidence", "1", "sha256"],
        vec!["evidence", "1", "access_scope"],
    ] {
        assert_eq!(
            parse_export_v1(without(&path).as_bytes(), &scope()),
            Err(ExportError::Malformed),
            "{path:?}"
        );
    }
}
