use portfolio_app::activity_derive::*;
use portfolio_app::knowledge_candidates::KnownEntity;
use portfolio_domain::registry::ActivityKind::*;

const NOW: &str = "2026-12-04T00:00:00Z";

fn repos() -> Vec<RepoInput> {
    serde_json::from_str(include_str!("../../../fixtures/activity/repos.json")).unwrap()
}
fn known(pairs: &[(&str, &str)]) -> Vec<KnownEntity> {
    pairs
        .iter()
        .map(|(id, name)| KnownEntity {
            id: (*id).into(),
            name: (*name).into(),
        })
        .collect()
}
fn run() -> Derived {
    derive(&repos(), &[], Config::default(), NOW).unwrap()
}
fn obs(d: &Derived, id: u64) -> &Observation {
    d.observations.iter().find(|o| o.repo_id == id).unwrap()
}

#[test]
fn human_work_is_meaningful_and_recent_is_not_dormant() {
    let d = run();
    let o = obs(&d, 1);
    assert_eq!(o.kind, MeaningfulWork);
    assert_eq!(o.occurred_at.as_deref(), Some("2026-11-20T09:00:00Z"));
    assert!(o.complete);
    assert!(d.dormancy.iter().all(|c| c.repo_id != 1));
}

#[test]
fn bot_only_pushes_are_metadata_by_type_or_login_suffix() {
    let o = &run().observations[1];
    assert_eq!((o.repo_id, o.kind), (2, Metadata));
    assert_eq!(o.occurred_at.as_deref(), Some("2026-12-01T00:00:00Z"));
}

#[test]
fn stale_mirror_with_fresh_pushed_at_is_metadata_and_never_dormant() {
    let d = run();
    assert_eq!(obs(&d, 3).kind, Metadata);
    assert!(d.dormancy.iter().all(|c| c.repo_id != 3));
}

#[test]
fn archived_keeps_its_observation_but_gets_no_dormancy() {
    let d = run();
    let o = obs(&d, 4);
    assert_eq!(
        (o.kind, o.flags.clone()),
        (MeaningfulWork, vec![Flag::Archived])
    );
    assert!(d.dormancy.iter().all(|c| c.repo_id != 4));
}

#[test]
fn old_fork_is_a_flagged_advisory_dormancy_candidate() {
    let c = run().dormancy.into_iter().find(|c| c.repo_id == 5).unwrap();
    assert_eq!(c.last_work_at, "2025-02-01T00:00:00Z");
    assert_eq!((c.window_days, c.flags.clone()), (180, vec![Flag::Fork]));
    assert!(c.idle_days > 600);
}

#[test]
fn window_is_configurable_and_boundary_inclusive() {
    let r = repos();
    // Repo 6 last worked 2026-11-01: 33 days before NOW.
    let at = |days| derive(&r, &[], Config { window_days: days }, NOW).unwrap();
    assert!(at(33).dormancy.iter().any(|c| c.repo_id == 6));
    assert!(at(34).dormancy.iter().all(|c| c.repo_id != 6));
}

#[test]
fn insufficient_data_is_unknown_and_unread_sources_block_dormancy() {
    let d = run();
    let o = obs(&d, 8);
    assert_eq!(
        (o.kind, o.occurred_at.clone(), o.complete),
        (Unknown, None, false)
    );
    let partial = obs(&d, 9);
    assert_eq!((partial.kind, partial.complete), (MeaningfulWork, false));
    assert!(d.dormancy.iter().all(|c| c.repo_id != 9 && c.repo_id != 8));
}

#[test]
fn unattributed_events_never_count_as_work() {
    assert_eq!(obs(&run(), 10).kind, Metadata);
}

#[test]
fn unparseable_event_date_makes_history_unknown() {
    let d = run();
    assert_eq!(obs(&d, 11).kind, Unknown);
    assert!(d.dormancy.iter().all(|c| c.repo_id != 11));
}

#[test]
fn links_match_names_only_and_flag_shared_and_multi_repo_cases() {
    let k = known(&[
        ("p1", "Alpha"),
        ("p2", "Platform"),
        ("p3", "platform"),
        ("p4", "Widget"),
        ("p5", "nothing"),
    ]);
    let d = derive(&repos(), &k, Config::default(), NOW).unwrap();
    let find = |r, p: &str| {
        d.links
            .iter()
            .find(|l| l.repo_id == r && l.project_id == p)
            .unwrap()
    };
    assert!(find(1, "p1").flags.is_empty());
    assert_eq!(find(1, "p1").label, Label::UnverifiedNameMatch);
    assert_eq!(
        find(1, "p1").evidence,
        ["github:repository:1", "registry:entity:p1"]
    );
    assert_eq!(find(6, "p2").flags, [Flag::SharedRepository]);
    assert_eq!(find(6, "p3").flags, [Flag::SharedRepository]);
    assert_eq!(find(7, "p4").flags, [Flag::MultipleRepositories]);
    assert_eq!(find(8, "p4").flags, [Flag::MultipleRepositories]);
    assert!(d.links.iter().all(|l| l.project_id != "p5"));
    assert_eq!(d.links.len(), 5);
}

#[test]
fn archived_and_fork_repositories_carry_their_flags_on_links() {
    let k = known(&[("p", "forky"), ("q", "archived thing")]);
    let d = derive(&repos(), &k, Config::default(), NOW).unwrap();
    assert_eq!(
        d.links.iter().find(|l| l.repo_id == 5).unwrap().flags,
        [Flag::Fork]
    );
    assert_eq!(
        d.links.iter().find(|l| l.repo_id == 4).unwrap().flags,
        [Flag::Archived]
    );
}

#[test]
fn output_is_deterministic_and_input_order_independent() {
    let k = known(&[("p2", "Platform"), ("p1", "Alpha")]);
    let mut r = repos();
    let a = derive(&r, &k, Config::default(), NOW).unwrap();
    r.reverse();
    let b = derive(&r, &k, Config::default(), NOW).unwrap();
    assert_eq!(a, b);
    assert!(a
        .observations
        .windows(2)
        .all(|w| w[0].repo_id < w[1].repo_id));
}

#[test]
fn bad_inputs_fail_closed() {
    let r = repos();
    assert_eq!(
        derive(&r, &[], Config::default(), "soon"),
        Err(DeriveError::BadNow)
    );
    assert_eq!(
        derive(&r, &[], Config { window_days: 0 }, NOW),
        Err(DeriveError::ZeroWindow)
    );
    let dup = [r[0].clone(), r[0].clone()];
    assert_eq!(
        derive(&dup, &[], Config::default(), NOW),
        Err(DeriveError::DuplicateRepo(1))
    );
    let bad = r#"[{"id":1,"full_name":"a/b","archived":false,"fork":false,"pushed_at":null,"commits":"unavailable","releases":"unavailable","pull_requests":"unavailable","extra":1}]"#;
    assert!(serde_json::from_str::<Vec<RepoInput>>(bad).is_err());
}

#[test]
fn bot_only_events_without_pushed_at_stay_metadata_and_never_dormant() {
    let mut r = repos();
    let ghost = r.iter_mut().find(|r| r.id == 2).unwrap();
    ghost.pushed_at = None;
    let d = derive(&r, &[], Config { window_days: 1 }, NOW).unwrap();
    let o = obs(&d, 2);
    assert_eq!(
        (o.kind, o.occurred_at.as_deref()),
        (Metadata, Some("2026-12-01T00:00:00Z"))
    );
    assert!(d.dormancy.iter().all(|c| c.repo_id != 2));
}

#[test]
fn snapshot_round_trips_and_rejects_another_binding_contract_or_version() {
    use portfolio_domain::source::SourceReadError;
    let report = DevelopmentReport {
        observed: repos(),
        unavailable: vec![42],
        complete: true,
    };
    let snap = DevelopmentSnapshot::new("b1".into(), NOW.into(), report);
    let back: DevelopmentSnapshot =
        serde_json::from_str(&serde_json::to_string(&snap).unwrap()).unwrap();
    assert_eq!(back, snap);
    assert_eq!(snap.verify("b1"), Ok(()));
    assert_eq!(snap.verify("b2"), Err(SourceReadError::Unauthorized));
    let mut other = snap.clone();
    other.contract = "portfolio-activity-v2".into();
    assert_eq!(other.verify("b1"), Err(SourceReadError::UnsupportedVersion));
    other = snap;
    other.schema_version = 2;
    assert_eq!(other.verify("b1"), Err(SourceReadError::UnsupportedVersion));
}

fn snapshot(repositories: Vec<RepoInput>) -> DevelopmentSnapshot {
    DevelopmentSnapshot::new(
        "b1".into(),
        NOW.into(),
        DevelopmentReport {
            observed: repositories,
            unavailable: vec![],
            complete: true,
        },
    )
}

#[test]
fn derived_document_names_the_exact_snapshot_it_came_from() {
    let snap = snapshot(repos());
    let a = derive_snapshot(&snap, &[], Config::default(), NOW).unwrap();
    assert_eq!(a.source_binding, "b1");
    assert_eq!(a.snapshot_sha256.len(), 64);
    assert_eq!(
        a,
        derive_snapshot(&snap, &[], Config::default(), NOW).unwrap()
    );
    let mut other = snap;
    other.generated_at = "2026-12-03T00:00:00Z".into();
    let b = derive_snapshot(&other, &[], Config::default(), NOW).unwrap();
    assert_ne!(a.snapshot_sha256, b.snapshot_sha256);
}

#[test]
fn snapshot_with_a_full_page_in_an_observed_source_is_rejected() {
    let mut r = repos();
    let full = r.iter_mut().find(|r| r.id == 1).unwrap();
    let event = Event {
        at: "2026-11-20T09:00:00Z".into(),
        actor: None,
    };
    full.commits = Read::Observed(vec![event; SOURCE_BOUND]);
    assert_eq!(
        derive_snapshot(&snapshot(r.clone()), &[], Config::default(), NOW),
        Err(DeriveError::OverBound(1))
    );
    if let Read::Observed(e) = &mut r[0].commits {
        e.pop();
    }
    assert!(derive_snapshot(&snapshot(r), &[], Config::default(), NOW).is_ok());
}
