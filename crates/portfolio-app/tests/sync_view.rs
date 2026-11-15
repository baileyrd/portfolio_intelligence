use portfolio_app::{sync::SyncRecord, sync_view::latest_repositories};
use portfolio_domain::source::SourceReadError;

fn record(id: u64, name: &str, archived: bool, at: &str, hash: &str) -> SyncRecord {
    SyncRecord {
        id,
        raw_json: format!(
            r#"{{"id":{id},"owner":{{"login":"acme"}},"name":"{name}","private":true,"archived":{archived},"fork":false}}"#
        ),
        content_sha256: hash.into(),
        response_sha256: "r".into(),
        response_url: "https://api.github.com/orgs/acme/repos?per_page=100&page=1".into(),
        retrieved_at: at.into(),
    }
}
#[test]
fn newest_version_wins_and_versions_are_counted() {
    let view = latest_repositories(&[
        record(2, "b", false, "2026-11-01T00:00:00Z", "h1"),
        record(1, "a", false, "2026-11-01T00:00:00Z", "h2"),
        record(1, "a", true, "2026-11-02T00:00:00Z", "h3"),
        record(1, "a", false, "2026-10-01T00:00:00Z", "h4"),
    ])
    .unwrap();
    assert_eq!(view.iter().map(|v| v.id).collect::<Vec<_>>(), [1, 2]);
    assert!(view[0].archived);
    assert_eq!(view[0].versions, 3);
    assert_eq!(view[0].full_name, "acme/a");
    assert_eq!(view[1].versions, 1);
}
#[test]
fn equal_time_breaks_ties_by_hash_deterministically() {
    let (a, b) = (
        record(1, "a", false, "t", "aa"),
        record(1, "a", true, "t", "bb"),
    );
    let forward = latest_repositories(&[a.clone(), b.clone()]).unwrap();
    let reverse = latest_repositories(&[b, a]).unwrap();
    assert_eq!(forward, reverse);
    assert_eq!(forward[0].content_sha256, "bb");
}
#[test]
fn malformed_rows_fail_closed() {
    let mut bad = record(1, "a", false, "t", "h");
    bad.raw_json = r#"{"id":1,"name":"a"}"#.into();
    assert_eq!(
        latest_repositories(&[bad]),
        Err(SourceReadError::Unavailable)
    );
    assert_eq!(latest_repositories(&[]).unwrap(), vec![]);
}
