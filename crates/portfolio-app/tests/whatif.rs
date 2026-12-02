use portfolio_app::whatif::*;
use portfolio_domain::prioritization::*;
use std::collections::BTreeSet;

const FIXTURE: &str = include_str!("../../../contracts/v1/examples/prioritization-whatif.json");

fn own(v: u32) -> Estimate {
    Estimate::Known {
        value: v,
        provenance: Provenance::OwnerEstimate {
            owner: "nano".into(),
            recorded_at: "t".into(),
        },
    }
}
fn unknown() -> Estimate {
    Estimate::Unknown {
        reason: "none".into(),
    }
}
fn assess(subject: &str, base: u32, effort: Estimate) -> Assessment {
    let e = Factor::ALL.map(|f| {
        (
            f,
            if f == Factor::RemainingEffort {
                effort.clone()
            } else {
                own(base)
            },
        )
    });
    Assessment::new(subject, e).unwrap()
}
fn config() -> PriorityConfig {
    PriorityConfig::new(Factor::ALL.map(|f| (f, 10)), 60, 10).unwrap()
}
fn graph() -> (Graph, Scenario) {
    let v: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    (
        serde_json::from_value(v["graph"].clone()).unwrap(),
        serde_json::from_value(v["scenario"].clone()).unwrap(),
    )
}
fn scenario(subject: &str, action: Action) -> Scenario {
    Scenario {
        id: "s".into(),
        subject: subject.into(),
        action,
        overrides: vec![],
    }
}
fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}
fn cmp(a: &[Assessment], g: &Graph, s: &Scenario) -> Comparison {
    compare(a, &config(), g, s, &|_| false).unwrap()
}
fn all() -> Vec<Assessment> {
    ["lib", "app", "tool", "loop-a", "loop-b"]
        .iter()
        .enumerate()
        .map(|(i, s)| assess(s, 50 + i as u32, own(10)))
        .collect()
}

#[test]
fn archive_reports_transitive_dependents_with_unknown_impact() {
    let (g, s) = graph();
    let c = cmp(&all(), &g, &s);
    let subjects: Vec<&str> = c.downstream.iter().map(|d| d.subject.as_str()).collect();
    assert_eq!(subjects, ["app", "tool"]);
    assert!(c
        .downstream
        .iter()
        .all(|d| d.effect == Effect::LosesPrerequisite));
    assert_eq!(
        c.baseline, c.projected,
        "no override, so ranking does not change"
    );
    assert!(c.rank_changes.is_empty());
    assert!(c.assumptions.iter().any(|a| a.contains("unknown unless")));
}

#[test]
fn overrides_change_the_projected_ranking_only() {
    let (g, _) = graph();
    let a = all();
    let mut s = scenario("lib", Action::Archive);
    s.overrides = vec![
        ("lib".into(), Factor::StrategicValue, own(100)),
        ("lib".into(), Factor::Reuse, own(100)),
    ];
    let c = cmp(&a, &g, &s);
    assert_eq!(c.baseline[0].score.subject, "loop-b");
    let moved = c.rank_changes.iter().find(|r| r.subject == "lib").unwrap();
    assert!(moved.after < moved.before);
    assert_eq!(cmp(&a, &g, &s), cmp(&a, &g, &s), "deterministic");
}

#[test]
fn bad_overrides_reject_the_scenario() {
    let (g, _) = graph();
    let mut s = scenario("lib", Action::Archive);
    s.overrides = vec![("ghost".into(), Factor::Reuse, own(1))];
    assert!(compare(&all(), &config(), &g, &s, &|_| false).is_err());
    s.overrides = vec![("lib".into(), Factor::Reuse, own(500))];
    assert!(compare(&all(), &config(), &g, &s, &|_| false).is_err());
}

#[test]
fn resume_is_blocked_by_unresolved_prerequisites() {
    let (g, _) = graph();
    let c = cmp(&all(), &g, &scenario("tool", Action::Resume));
    assert_eq!(
        c.feasibility,
        Feasibility::Blocked {
            unresolved: vec!["app".into()]
        }
    );
    let ok = cmp(&all(), &g, &scenario("app", Action::Resume));
    assert_eq!(ok.feasibility, Feasibility::NoKnownBlocker);
    assert_eq!(ok.downstream[0].effect, Effect::GainsProgress);
}

#[test]
fn cycles_are_reported_never_feasible() {
    let (g, _) = graph();
    for subject in ["loop-a", "loop-b"] {
        let c = cmp(&all(), &g, &scenario(subject, Action::Resume));
        assert_eq!(
            c.feasibility,
            Feasibility::Cyclic {
                cycle: vec!["loop-a".into(), "loop-b".into()]
            }
        );
    }
    let c = cmp(&all(), &g, &scenario("loop-a", Action::Archive));
    assert!(matches!(c.feasibility, Feasibility::Cyclic { .. }));
    // Cycle-safe traversal: dependents of a cycle member terminate and exclude the subject.
    assert_eq!(c.downstream.len(), 1);
}

#[test]
fn unknown_effort_or_nodes_cannot_look_feasible() {
    let (g, _) = graph();
    let mut a = all();
    a[1] = assess("app", 50, unknown());
    let c = cmp(&a, &g, &scenario("app", Action::Resume));
    assert!(
        matches!(&c.feasibility, Feasibility::Unknown { reasons } if reasons[0].contains("effort"))
    );
    let c = cmp(&all(), &g, &scenario("ghost", Action::Archive));
    assert!(matches!(c.feasibility, Feasibility::Unknown { .. }));
    let c = cmp(
        &all(),
        &g,
        &scenario(
            "lib",
            Action::Consolidate {
                into: "ghost".into(),
            },
        ),
    );
    assert!(matches!(c.feasibility, Feasibility::Unknown { .. }));
    let c = cmp(
        &all(),
        &g,
        &scenario("lib", Action::Consolidate { into: "app".into() }),
    );
    assert_eq!(c.feasibility, Feasibility::NoKnownBlocker);
    assert!(c.assumptions.iter().any(|x| x.contains("re-pointing")));
}

#[test]
fn graph_rejects_unknown_fields_and_reads_resolved() {
    let (g, _) = graph();
    assert_eq!(g.resolved, set(&["lib"]));
    let bad = r#"{"prerequisites":{},"resolved":[],"apply":true}"#;
    assert!(serde_json::from_str::<Graph>(bad).is_err());
    let bad = r#"{"id":"s","subject":"x","action":{"kind":"archive"},"overrides":[],"priority":1}"#;
    assert!(serde_json::from_str::<Scenario>(bad).is_err());
}
