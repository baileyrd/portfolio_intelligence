use portfolio_domain::prioritization::*;

const ASSESSMENT: &str =
    include_str!("../../../contracts/v1/examples/prioritization-assessment.json");
const CONFIG: &str = include_str!("../../../contracts/v1/examples/prioritization-config.json");

fn own(v: u32) -> Estimate {
    Estimate::Known {
        value: v,
        provenance: Provenance::OwnerEstimate {
            owner: "nano".into(),
            recorded_at: "2026-11-30T21:00:00Z".into(),
        },
    }
}
fn all(e: Estimate) -> Vec<(Factor, Estimate)> {
    Factor::ALL.iter().map(|f| (*f, e.clone())).collect()
}
fn weights(w: u32) -> Vec<(Factor, u32)> {
    Factor::ALL.iter().map(|f| (*f, w)).collect()
}
fn mutate(json: &str, f: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut v: serde_json::Value = serde_json::from_str(json).unwrap();
    f(&mut v);
    v.to_string()
}

#[test]
fn fixture_distinguishes_measured_owner_inferred_and_unknown() {
    let a: Assessment = serde_json::from_str(ASSESSMENT).unwrap();
    let kind = |f| match a.estimate(f) {
        Estimate::Known { provenance, .. } => match provenance {
            Provenance::Measured { .. } => "measured",
            Provenance::OwnerEstimate { .. } => "owner",
            Provenance::Inferred { .. } => "inferred",
        },
        Estimate::Unknown { .. } => "unknown",
    };
    assert_eq!(kind(Factor::Maturity), "measured");
    assert_eq!(kind(Factor::StrategicValue), "owner");
    assert_eq!(kind(Factor::Reuse), "inferred");
    assert_eq!(kind(Factor::RemainingEffort), "unknown");
}

#[test]
fn assessment_round_trips() {
    let a: Assessment = serde_json::from_str(ASSESSMENT).unwrap();
    let again: Assessment = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert_eq!(a, again);
}

#[test]
fn missing_factor_rejects_instead_of_defaulting() {
    let mut e = all(own(10));
    e.pop();
    let err = Assessment::new("p", e).unwrap_err();
    assert_eq!(
        err,
        PriorityError::MissingFactor(Factor::EvidenceConfidence)
    );
}

#[test]
fn duplicate_factor_rejects() {
    let mut e = all(own(10));
    e.push((Factor::Reuse, own(5)));
    assert_eq!(
        Assessment::new("p", e).unwrap_err(),
        PriorityError::DuplicateFactor(Factor::Reuse)
    );
}

#[test]
fn unknown_stays_unknown_and_needs_a_reason() {
    let unknown = |r: &str| Estimate::Unknown { reason: r.into() };
    let a = Assessment::new("p", all(unknown("none yet"))).unwrap();
    assert!(matches!(
        a.estimate(Factor::RemainingEffort),
        Estimate::Unknown { .. }
    ));
    assert_eq!(
        Assessment::new("p", all(unknown(" "))).unwrap_err(),
        PriorityError::EmptyField("reason")
    );
}

#[test]
fn score_out_of_range_rejects_but_effort_is_not_a_score() {
    let mut e = all(own(10));
    e[0].1 = own(101);
    assert!(matches!(
        Assessment::new("p", e).unwrap_err(),
        PriorityError::OutOfRange {
            factor: Factor::StrategicValue,
            ..
        }
    ));
    let mut e = all(own(10));
    e[3].1 = own(500);
    assert!(Assessment::new("p", e).is_ok());
}

#[test]
fn known_values_need_provenance() {
    let bare = Estimate::Known {
        value: 1,
        provenance: Provenance::Measured {
            evidence_ids: vec![],
        },
    };
    assert_eq!(
        Assessment::new("p", all(bare)).unwrap_err(),
        PriorityError::MissingProvenance(Factor::StrategicValue)
    );
    let anon = Estimate::Known {
        value: 1,
        provenance: Provenance::OwnerEstimate {
            owner: "".into(),
            recorded_at: "t".into(),
        },
    };
    assert_eq!(
        Assessment::new("p", all(anon)).unwrap_err(),
        PriorityError::EmptyField("owner")
    );
}

#[test]
fn assessment_cannot_carry_a_board_priority() {
    for field in ["priority", "mill_board_priority"] {
        let json = mutate(ASSESSMENT, |v| v[field] = 1.into());
        assert!(
            serde_json::from_str::<Assessment>(&json).is_err(),
            "{field}"
        );
    }
    let json = mutate(ASSESSMENT, |v| v["schema_version"] = 2.into());
    assert!(serde_json::from_str::<Assessment>(&json).is_err());
}

#[test]
fn config_fixture_parses() {
    let c: PriorityConfig = serde_json::from_str(CONFIG).unwrap();
    assert_eq!(c.weight(Factor::Reuse), 10);
}

#[test]
fn config_rejects_invalid_weights_and_ceilings() {
    let mut w = weights(10);
    w.pop();
    assert_eq!(
        PriorityConfig::new(w, 60, 10).unwrap_err(),
        PriorityError::MissingWeight(Factor::EvidenceConfidence)
    );
    assert_eq!(
        PriorityConfig::new(weights(0), 60, 10).unwrap_err(),
        PriorityError::ZeroWeights
    );
    assert_eq!(
        PriorityConfig::new(weights(101), 60, 10).unwrap_err(),
        PriorityError::WeightTooLarge(Factor::StrategicValue)
    );
    assert_eq!(
        PriorityConfig::new(weights(1), 0, 10).unwrap_err(),
        PriorityError::ZeroCeiling("effort_ceiling_days")
    );
    assert_eq!(
        PriorityConfig::new(weights(1), 60, 0).unwrap_err(),
        PriorityError::ZeroCeiling("dependency_ceiling")
    );
    let json = mutate(CONFIG, |v| v["weights"][0][1] = (-1).into());
    assert!(serde_json::from_str::<PriorityConfig>(&json).is_err());
    let json = mutate(CONFIG, |v| v["defaults"] = true.into());
    assert!(serde_json::from_str::<PriorityConfig>(&json).is_err());
}

#[test]
fn normalization_inverts_costs_and_clamps_at_ceilings() {
    let c = PriorityConfig::new(weights(1), 60, 10).unwrap();
    assert_eq!(c.normalize(Factor::Reuse, 70), 70);
    assert_eq!(c.normalize(Factor::TechnicalRisk, 30), 70);
    assert_eq!(c.normalize(Factor::RemainingEffort, 0), 100);
    assert_eq!(c.normalize(Factor::RemainingEffort, 30), 50);
    assert_eq!(c.normalize(Factor::RemainingEffort, 600), 0);
    assert_eq!(c.normalize(Factor::Dependencies, 3), 70);
    assert_eq!(c.normalize(Factor::Dependencies, u32::MAX), 0);
}
