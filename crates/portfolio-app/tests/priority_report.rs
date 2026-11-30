use portfolio_app::priority_report::*;
use portfolio_app::whatif::{Action, Feasibility, Graph};
use portfolio_domain::prioritization::*;

const ASSESSMENT: &str =
    include_str!("../../../contracts/v1/examples/prioritization-assessment.json");

fn own(v: u32) -> Estimate {
    Estimate::Known {
        value: v,
        provenance: Provenance::OwnerEstimate {
            owner: "nano".into(),
            recorded_at: "t".into(),
        },
    }
}
fn measured(v: u32, ev: &str) -> Estimate {
    Estimate::Known {
        value: v,
        provenance: Provenance::Measured {
            evidence_ids: vec![ev.into()],
        },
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
fn graph(edges: &[(&str, &[&str])], resolved: &[&str]) -> Graph {
    Graph {
        prerequisites: edges
            .iter()
            .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
            .collect(),
        resolved: resolved.iter().map(|s| s.to_string()).collect(),
    }
}
fn run(a: &[Assessment], g: &Graph) -> Report {
    report(a, &config(), g, &|_| false)
}

#[test]
fn recommends_the_top_subject_free_of_known_blockers() {
    // `high` ranks first but needs unresolved `dep`; `mid` is free.
    let a = [
        assess("high", 90, own(5)),
        assess("mid", 60, own(5)),
        assess("low", 30, own(5)),
    ];
    let g = graph(&[("high", &["dep"]), ("mid", &[]), ("low", &[])], &[]);
    let r = run(&a, &g);
    let n = r.next_action.as_ref().unwrap();
    assert_eq!(
        (n.subject.as_str(), n.action.clone()),
        ("mid", Action::Resume)
    );
    assert!(n.why_now[0].starts_with("Ranked #2"));
    assert!(r.reason.is_none());
    let alts: Vec<(&str, bool)> = r
        .alternatives
        .iter()
        .map(|x| {
            (
                x.subject.as_str(),
                matches!(x.feasibility, Feasibility::Blocked { .. }),
            )
        })
        .collect();
    assert_eq!(alts, [("high", true), ("low", false)]);
}

#[test]
fn no_recommendation_when_everything_is_blocked_or_unknown() {
    let unk = Estimate::Unknown {
        reason: "none".into(),
    };
    let a = [assess("a", 90, unk.clone()), assess("b", 50, own(5))];
    let g = graph(&[("a", &[]), ("b", &["a"]), ("c", &["b"])], &[]);
    let r = run(&a, &g);
    assert!(r.next_action.is_none());
    assert!(r.reason.as_ref().unwrap().contains("No scored subject"));
    assert_eq!(r.alternatives.len(), 2);
}

#[test]
fn estimates_stay_labelled_and_evidence_is_cited_once() {
    let mut e: Vec<_> = Factor::ALL.map(|f| (f, own(70))).into();
    e[2].1 = measured(70, "ev-9");
    e[1].1 = measured(70, "ev-9");
    e[3].1 = own(5);
    let a = [Assessment::new("p", e).unwrap()];
    let r = run(&a, &graph(&[("p", &[])], &[]));
    let n = r.next_action.unwrap();
    assert_eq!(n.evidence_ids, vec!["ev-9".to_string()]);
    assert!(!n.estimated_factors.contains(&Factor::Reuse));
    assert!(!n.estimated_factors.contains(&Factor::Maturity));
    assert!(n.estimated_factors.contains(&Factor::StrategicValue));
}

#[test]
fn missingness_and_knobs_are_reported() {
    let fixture: Assessment = serde_json::from_str(ASSESSMENT).unwrap();
    let a = [fixture, assess("p", 50, own(5))];
    let r = run(&a, &graph(&[], &[]));
    let effort = r
        .factor_coverage
        .iter()
        .find(|c| c.factor == Factor::RemainingEffort)
        .unwrap();
    assert_eq!(
        (effort.coverage.unknown, effort.coverage.owner_estimate),
        (1, 1)
    );
    let maturity = r
        .factor_coverage
        .iter()
        .find(|c| c.factor == Factor::Maturity)
        .unwrap();
    assert_eq!(maturity.coverage.measured, 1);
    assert_eq!(r.factor_coverage.len(), Factor::ALL.len());
    assert_eq!(
        (r.knobs.effort_ceiling_days, r.knobs.dependency_ceiling),
        (60, 10)
    );
    assert!(r.knobs.weights.iter().all(|(_, w)| *w == 10));
}

#[test]
fn json_report_is_deterministic_and_advisory_only() {
    let a = [
        assess("a", 80, own(5)),
        assess("b", 60, own(5)),
        assess("c", 60, own(5)),
    ];
    let g = graph(&[("a", &[]), ("b", &[]), ("c", &[])], &[]);
    let mut rev = a.to_vec();
    rev.reverse();
    let (j1, j2) = (
        serde_json::to_string(&run(&a, &g)).unwrap(),
        serde_json::to_string(&run(&rev, &g)).unwrap(),
    );
    assert_eq!(j1, j2);
    let v: serde_json::Value = serde_json::from_str(&j1).unwrap();
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["next_action"]["action"]["kind"], "resume");
    assert!(!j1.contains("mill_board") && !j1.contains("\"assignee\""));
}
