use portfolio_app::{
    activity::{targets, ActivityReport, ActivitySnapshot, RepositoryActivity, CONTRACT},
    city_view::{city, with_activity, Author, CiState, ReviewCounts},
    sync::SyncRecord,
};
use portfolio_domain::source::SourceReadError;

const EXAMPLE: &str = include_str!("../../../contracts/v1/examples/activity.json");

fn record(id: u64, archived: bool) -> SyncRecord {
    SyncRecord {
        id,
        raw_json: format!(
            r#"{{"id":{id},"owner":{{"login":"acme"}},"name":"r{id}","private":true,"archived":{archived},"fork":false}}"#
        ),
        content_sha256: format!("h{id}"),
        response_sha256: "r".into(),
        response_url: "https://api.github.com/orgs/acme/repos?per_page=100&page=1".into(),
        retrieved_at: "t".into(),
    }
}
fn observed(id: u64) -> RepositoryActivity {
    RepositoryActivity {
        id,
        retrieved_at: "t2".into(),
        open_pr_count: 3,
        open_issue_count: 0,
        authors: vec![Author {
            login: "octo-dev".into(),
            account_type: "User".into(),
            open_pr_count: 3,
        }],
        ci_state: Some(CiState::Failing),
        review: Some(ReviewCounts {
            awaiting_review: 2,
            changes_requested: 0,
            approved: 1,
        }),
    }
}
fn snapshot(observed: Vec<RepositoryActivity>, unavailable: Vec<u64>) -> ActivitySnapshot {
    let report = ActivityReport {
        observed,
        unavailable,
        complete: true,
    };
    ActivitySnapshot::new("binding".into(), "now".into(), report)
}

#[test]
fn targets_are_the_latest_unarchived_repositories() {
    let list = targets(&[record(2, true), record(1, false)]).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].id, list[0].owner.as_str(), list[0].name.as_str()),
        (1, "acme", "r1")
    );
    let mut bad = record(1, false);
    bad.raw_json = "{}".into();
    assert_eq!(targets(&[bad]), Err(SourceReadError::Unavailable));
}

#[test]
fn merge_fills_observed_repositories_and_leaves_the_rest_not_observed() {
    let base = city(&[record(1, false), record(2, false)], "now").unwrap();
    let merged = with_activity(base, &snapshot(vec![observed(1)], vec![2]));
    let [a, b] = &merged.repositories[..] else {
        panic!("expected two repositories");
    };
    // Zero is an observation; it must not collapse into "not observed".
    assert_eq!((a.open_pr_count, a.open_issue_count), (Some(3), Some(0)));
    assert_eq!(a.authors.as_ref().unwrap()[0].login, "octo-dev");
    assert_eq!(
        (b.open_pr_count, b.open_issue_count, &b.authors),
        (None, None, &None)
    );
    assert_eq!(a.ci_state, Some(CiState::Failing));
    assert_eq!(a.review.as_ref().unwrap().awaiting_review, 2);
    assert!(b.ci_state.is_none() && b.review.is_none());
}

#[test]
fn merged_activity_keeps_its_own_observation_times() {
    // Metadata synced at "t", activity read at "t2" in a snapshot made at
    // "snap", document generated at "doc": four distinct times survive.
    let base = city(&[record(1, false), record(2, false)], "doc").unwrap();
    let mut snap = snapshot(vec![observed(1)], vec![2]);
    snap.generated_at = "snap".into();
    let merged = with_activity(base, &snap);
    assert_eq!(merged.generated_at, "doc");
    assert_eq!(merged.activity_generated_at.as_deref(), Some("snap"));
    let [a, b] = &merged.repositories[..] else {
        panic!("expected two repositories");
    };
    assert_eq!(
        (a.retrieved_at.as_str(), a.activity_retrieved_at.as_deref()),
        ("t", Some("t2"))
    );
    // Unavailable in the snapshot: no activity time, as with no counts.
    assert_eq!(
        (b.retrieved_at.as_str(), &b.activity_retrieved_at),
        ("t", &None)
    );
}

#[test]
fn snapshot_is_rejected_under_another_binding_contract_or_version() {
    let good = snapshot(vec![], vec![]);
    assert_eq!(good.verify("binding"), Ok(()));
    assert_eq!(good.verify("other"), Err(SourceReadError::Unauthorized));
    let mut wrong = good.clone();
    wrong.contract = "portfolio-city-v1".into();
    assert_eq!(
        wrong.verify("binding"),
        Err(SourceReadError::UnsupportedVersion)
    );
    // A version 1 snapshot predates CI and review fields: read again, never upgrade.
    let mut older = good.clone();
    older.schema_version = 1;
    older.contract = "portfolio-activity-v1".into();
    assert_eq!(
        older.verify("binding"),
        Err(SourceReadError::UnsupportedVersion)
    );
    let mut newer = good;
    newer.schema_version = 3;
    assert_eq!(
        newer.verify("binding"),
        Err(SourceReadError::UnsupportedVersion)
    );
}

#[test]
fn published_example_matches_the_types_and_unknown_fields_are_rejected() {
    let example: ActivitySnapshot = serde_json::from_str(EXAMPLE).unwrap();
    assert_eq!(
        (example.schema_version, example.contract.as_str()),
        (2, CONTRACT)
    );
    assert!(!example.unavailable.is_empty());
    let again = serde_json::to_value(&example).unwrap();
    assert_eq!(
        again,
        serde_json::from_str::<serde_json::Value>(EXAMPLE).unwrap()
    );
    let extra = EXAMPLE.replacen(r#""complete""#, r#""surprise": 1, "complete""#, 1);
    assert!(serde_json::from_str::<ActivitySnapshot>(&extra).is_err());
}
