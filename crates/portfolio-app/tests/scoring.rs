use portfolio_app::scoring::*;
use portfolio_domain::prioritization::*;

const ASSESSMENT: &str =
    include_str!("../../../contracts/v1/examples/prioritization-assessment.json");
const CONFIG: &str = include_str!("../../../contracts/v1/examples/prioritization-config.json");

fn fresh(_: &str) -> bool {
    false
}
fn fixture() -> (Assessment, PriorityConfig) {
    (
        serde_json::from_str(ASSESSMENT).unwrap(),
        serde_json::from_str(CONFIG).unwrap(),
    )
}
fn own(v: u32) -> Estimate {
    Estimate::Known {
        value: v,
        provenance: Provenance::OwnerEstimate {
            owner: "nano".into(),
            recorded_at: "t".into(),
        },
    }
}
/// Every factor `base`, then `overrides` replace it.
fn assess(subject: &str, base: Estimate, overrides: &[(Factor, Estimate)]) -> Assessment {
    let e = Factor::ALL.iter().map(|f| {
        let v = overrides
            .iter()
            .find(|(o, _)| o == f)
            .map_or(&base, |(_, v)| v);
        (*f, v.clone())
    });
    Assessment::new(subject, e).unwrap()
}
fn weights(w: u32) -> Vec<(Factor, u32)> {
    Factor::ALL.iter().map(|f| (*f, w)).collect()
}
fn unknown() -> Estimate {
    Estimate::Unknown {
        reason: "none".into(),
    }
}

#[test]
fn golden_fixture_score_reproduces_by_hand() {
    let (a, c) = fixture();
    let s = score(&a, &c, &fresh);
    // Known normalized: 80+60+40+70(risk)+80(deps)+50+80(opp)+90+70 = 620, weight 10 each.
    assert_eq!(s.known_weight, 90);
    assert_eq!(s.total_weight, 100);
    assert_eq!(s.coverage_pct, 90);
    assert_eq!(s.score_milli, Some(6200 * 1000 / 90));
    assert_eq!(s.unknown, vec![Factor::RemainingEffort]);
    assert!(!s.low_confidence);
}

#[test]
fn every_contribution_is_listed_labelled_and_sums_to_the_score() {
    let (a, c) = fixture();
    let s = score(&a, &c, &fresh);
    assert_eq!(s.contributions.len(), 9);
    let sum: u64 = s.contributions.iter().map(|x| x.weighted).sum();
    assert_eq!(s.score_milli, Some(sum * MILLI / u64::from(s.known_weight)));
    let label = |f| {
        s.contributions
            .iter()
            .find(|x| x.factor == f)
            .unwrap()
            .label
    };
    assert_eq!(label(Factor::Maturity), Label::Measured);
    assert_eq!(label(Factor::StrategicValue), Label::OwnerEstimate);
    assert_eq!(label(Factor::Reuse), Label::Inferred);
    let risk = s
        .contributions
        .iter()
        .find(|x| x.factor == Factor::TechnicalRisk)
        .unwrap();
    assert_eq!((risk.raw, risk.normalized), (30, 70));
}

#[test]
fn missing_effort_is_not_zero() {
    let c = PriorityConfig::new(weights(10), 60, 10).unwrap();
    let eff = |e| assess("p", own(50), &[(Factor::RemainingEffort, e)]);
    let unk = score(&eff(unknown()), &c, &fresh);
    let zero = score(&eff(own(0)), &c, &fresh);
    let big = score(&eff(own(60)), &c, &fresh);
    assert!(unk.unknown.contains(&Factor::RemainingEffort));
    assert!(unk
        .contributions
        .iter()
        .all(|x| x.factor != Factor::RemainingEffort));
    assert!(
        zero.score_milli > unk.score_milli,
        "zero effort is the best case, not unknown"
    );
    assert!(big.score_milli < unk.score_milli);
}

#[test]
fn monotonic_in_every_factor_by_direction() {
    let c = PriorityConfig::new(weights(10), 60, 10).unwrap();
    for f in Factor::ALL {
        let at = |v| score(&assess("p", own(50), &[(f, own(v))]), &c, &fresh).score_milli;
        let values: Vec<u32> = if f.unit() == Unit::Score {
            (0..=100).step_by(10).collect()
        } else {
            (0..=70).step_by(5).collect()
        };
        for pair in values.windows(2) {
            let (lo, hi) = (at(pair[0]), at(pair[1]));
            match f.direction() {
                Direction::Benefit => assert!(lo <= hi, "{f:?} {pair:?}"),
                Direction::Cost => assert!(lo >= hi, "{f:?} {pair:?}"),
            }
        }
    }
}

#[test]
fn sensitivity_to_weights_is_exact_and_zero_weight_is_ignored() {
    let base = assess(
        "p",
        own(50),
        &[(Factor::StrategicValue, own(100)), (Factor::Reuse, own(0))],
    );
    let w = |sv, reuse| {
        let mut v = weights(0);
        v[0].1 = sv;
        v[1].1 = reuse;
        PriorityConfig::new(v, 60, 10).unwrap()
    };
    assert_eq!(score(&base, &w(1, 1), &fresh).score_milli, Some(50_000));
    assert_eq!(score(&base, &w(3, 1), &fresh).score_milli, Some(75_000));
    let ignored = score(&base, &w(1, 0), &fresh);
    assert_eq!(ignored.score_milli, Some(100_000));
    assert_eq!(ignored.contributions.len(), 1);
    assert!(ignored.unknown.is_empty());
}

#[test]
fn low_confidence_is_labelled() {
    let c = PriorityConfig::new(weights(10), 60, 10).unwrap();
    let mostly_unknown = assess("a", unknown(), &[(Factor::Reuse, own(90))]);
    let s = score(&mostly_unknown, &c, &fresh);
    assert_eq!(s.coverage_pct, 10);
    assert!(s.low_confidence);
    let weak = assess("b", own(90), &[(Factor::EvidenceConfidence, own(20))]);
    assert!(score(&weak, &c, &fresh).low_confidence);
    let none = score(&assess("c", unknown(), &[]), &c, &fresh);
    assert_eq!(none.score_milli, None);
    assert!(none.low_confidence);
}

#[test]
fn stale_evidence_is_flagged_not_dropped() {
    let (a, c) = fixture();
    let s = score(&a, &c, &|id| id == "ev-1");
    let stale: Vec<Factor> = s
        .contributions
        .iter()
        .filter(|x| x.stale)
        .map(|x| x.factor)
        .collect();
    assert_eq!(stale, vec![Factor::Maturity, Factor::Dependencies]);
    assert_eq!(s.score_milli, score(&a, &c, &fresh).score_milli);
}

#[test]
fn ranking_is_stable_with_ties_and_unscored_last() {
    let c = PriorityConfig::new(weights(10), 60, 10).unwrap();
    let hi = assess("hi", own(90), &[]);
    let t1 = assess("tie-b", own(50), &[]);
    let t2 = assess("tie-a", own(50), &[]);
    let none = assess("none", unknown(), &[]);
    let forward = rank(
        &[none.clone(), t1.clone(), hi.clone(), t2.clone()],
        &c,
        &fresh,
    );
    let backward = rank(&[t2, hi, t1, none], &c, &fresh);
    assert_eq!(forward, backward);
    let order: Vec<&str> = forward.iter().map(|r| r.score.subject.as_str()).collect();
    assert_eq!(order, ["hi", "tie-a", "tie-b", "none"]);
    let ties: Vec<bool> = forward.iter().map(|r| r.tied_with_previous).collect();
    assert_eq!(ties, [false, false, true, false]);
    assert_eq!(forward[3].position, 4);
}
