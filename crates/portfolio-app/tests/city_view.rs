use portfolio_app::{
    city_view::{city, CiState, City, CONTRACT, SCHEMA_VERSION},
    sync::SyncRecord,
};
use portfolio_domain::source::SourceReadError;

const EXAMPLE: &str = include_str!("../../../contracts/v1/examples/city.json");

fn record(id: u64, extra: &str, at: &str, hash: &str) -> SyncRecord {
    SyncRecord {
        id,
        raw_json: format!(
            r#"{{"id":{id},"owner":{{"login":"acme"}},"name":"r{id}","private":true,"archived":false,"fork":false{extra}}}"#
        ),
        content_sha256: hash.into(),
        response_sha256: "r".into(),
        response_url: "https://api.github.com/orgs/acme/repos?per_page=100&page=1".into(),
        retrieved_at: at.into(),
    }
}

#[test]
fn pushed_at_comes_from_the_newest_version_and_activity_is_not_observed() {
    let view = city(
        &[
            record(2, "", "t1", "h1"),
            record(1, r#","pushed_at":"2026-10-01T00:00:00Z""#, "t1", "h2"),
            record(1, r#","pushed_at":"2026-11-01T00:00:00Z""#, "t2", "h3"),
        ],
        "now",
    )
    .unwrap();
    assert_eq!(
        (view.schema_version, view.contract.as_str()),
        (2, "portfolio-city-v2")
    );
    assert_eq!((SCHEMA_VERSION, CONTRACT), (2, "portfolio-city-v2"));
    assert_eq!(view.activity_generated_at, None);
    assert_eq!(view.generated_at, "now");
    let [a, b] = &view.repositories[..] else {
        panic!("expected two repositories");
    };
    assert_eq!(a.full_name, "acme/r1");
    assert_eq!(a.pushed_at.as_deref(), Some("2026-11-01T00:00:00Z"));
    assert_eq!(b.pushed_at, None);
    for r in &view.repositories {
        assert_eq!((r.open_pr_count, r.open_issue_count), (None, None));
        assert!(r.ci_state.is_none() && r.review.is_none() && r.authors.is_none());
        assert_eq!(r.activity_retrieved_at, None);
    }
}

#[test]
fn combined_issue_count_and_non_string_push_time_are_never_copied() {
    let view = city(
        &[record(
            1,
            r#","open_issues_count":7,"pushed_at":null"#,
            "t",
            "h",
        )],
        "now",
    )
    .unwrap();
    assert_eq!(view.repositories[0].open_issue_count, None);
    assert_eq!(view.repositories[0].pushed_at, None);
    let wire = serde_json::to_value(&view).unwrap();
    assert!(wire["repositories"][0]["open_issue_count"].is_null());
}

#[test]
fn an_unreadable_push_time_is_not_observed() {
    let rows: Vec<_> = ["yesterday", "2026-13-01T00:00:00Z", "2026-11-01", ""]
        .iter()
        .enumerate()
        .map(|(i, at)| {
            let extra = format!(r#","pushed_at":"{at}""#);
            record(i as u64 + 1, &extra, "t", "h")
        })
        .collect();
    let view = city(&rows, "now").unwrap();
    assert_eq!(view.repositories.len(), 4);
    assert!(view.repositories.iter().all(|r| r.pushed_at.is_none()));
}

#[test]
fn malformed_rows_fail_closed_and_empty_history_is_an_empty_city() {
    let mut bad = record(1, "", "t", "h");
    bad.raw_json = r#"{"id":1,"name":"a"}"#.into();
    assert_eq!(city(&[bad], "now"), Err(SourceReadError::Unavailable));
    assert!(city(&[], "now").unwrap().repositories.is_empty());
}

#[test]
fn published_example_matches_the_contract_types() {
    let example: City = serde_json::from_str(EXAMPLE).unwrap();
    assert_eq!(
        (example.schema_version, example.contract.as_str()),
        (SCHEMA_VERSION, CONTRACT)
    );
    assert!(example.note.contains("SYNTHETIC"));
    assert!(example
        .repositories
        .iter()
        .any(|r| r.ci_state == Some(CiState::Failing)));
    assert!(example
        .repositories
        .iter()
        .any(|r| r.open_pr_count.is_none()));
    // The example round-trips: no field is dropped or renamed on the way out.
    let again: serde_json::Value = serde_json::to_value(&example).unwrap();
    assert_eq!(
        again,
        serde_json::from_str::<serde_json::Value>(EXAMPLE).unwrap()
    );
}

#[test]
fn unknown_fields_and_states_are_rejected() {
    let with = |from: &str, to: &str| EXAMPLE.replacen(from, to, 1);
    let extra = with(r#""schema_version""#, r#""surprise": 1, "schema_version""#);
    assert!(serde_json::from_str::<City>(&extra).is_err());
    let state = with(r#""failing""#, r#""on_fire""#);
    assert!(serde_json::from_str::<City>(&state).is_err());
    let nested = with(r#""account_type""#, r#""agent": "claude", "account_type""#);
    assert!(serde_json::from_str::<City>(&nested).is_err());
}
