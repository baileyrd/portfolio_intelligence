//! Read-only priority and next-action report (#1045 / M6.4).
//!
//! Serializable, deterministic and advisory. It recommends at most one bounded action (resume one
//! subject) and only when nothing known blocks it; it never assigns, schedules or reprioritizes
//! Mill Board (D1, D9). Estimates stay labelled as estimates, and missing factors stay visible.
use crate::scoring::{rank, Label, Ranked};
use crate::whatif::{feasibility, Action, Feasibility, Graph, Scenario};
use portfolio_domain::prioritization::{Assessment, Estimate, Factor, PriorityConfig, Provenance};
use serde::Serialize;
use std::collections::BTreeSet;

pub const SCHEMA_VERSION: u32 = 1;
const ALTERNATIVES: usize = 3;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct NextAction {
    pub subject: String,
    /// Always a resume recommendation: the report never proposes code or status changes.
    pub action: Action,
    pub why_now: Vec<String>,
    pub evidence_ids: Vec<String>,
    /// Factors behind the score that are owner estimates or inferences, not measurements.
    pub estimated_factors: Vec<Factor>,
    pub score: Ranked,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Alternative {
    pub subject: String,
    pub position: usize,
    pub feasibility: Feasibility,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Coverage {
    pub measured: usize,
    pub owner_estimate: usize,
    pub inferred: usize,
    pub unknown: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct FactorCoverage {
    pub factor: Factor,
    pub weight: u32,
    pub coverage: Coverage,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Knobs {
    pub weights: Vec<(Factor, u32)>,
    pub effort_ceiling_days: u32,
    pub dependency_ceiling: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub ranking: Vec<Ranked>,
    /// `None` when no ranked subject is free of known blockers; `reason` then says why.
    pub next_action: Option<NextAction>,
    pub reason: Option<String>,
    pub alternatives: Vec<Alternative>,
    pub factor_coverage: Vec<FactorCoverage>,
    pub knobs: Knobs,
}

fn resume(subject: &str) -> Scenario {
    Scenario {
        id: format!("resume-{subject}"),
        subject: subject.to_owned(),
        action: Action::Resume,
        overrides: vec![],
    }
}

fn coverage(assessments: &[Assessment], factor: Factor) -> Coverage {
    let mut c = Coverage::default();
    for a in assessments {
        match a.estimate(factor) {
            Estimate::Unknown { .. } => c.unknown += 1,
            Estimate::Known { provenance, .. } => match provenance {
                Provenance::Measured { .. } => c.measured += 1,
                Provenance::OwnerEstimate { .. } => c.owner_estimate += 1,
                Provenance::Inferred { .. } => c.inferred += 1,
            },
        }
    }
    c
}

pub(crate) fn evidence(a: &Assessment) -> Vec<String> {
    let ids: BTreeSet<&String> = Factor::ALL
        .iter()
        .filter_map(|f| match a.estimate(*f) {
            Estimate::Known { provenance, .. } => Some(provenance),
            Estimate::Unknown { .. } => None,
        })
        .flat_map(|p| match p {
            Provenance::Measured { evidence_ids } | Provenance::Inferred { evidence_ids, .. } => {
                evidence_ids.as_slice()
            }
            Provenance::OwnerEstimate { .. } => &[],
        })
        .collect();
    ids.into_iter().cloned().collect()
}

fn why_now(r: &Ranked) -> Vec<String> {
    let s = &r.score;
    let mut why = vec![match s.score_milli {
        Some(m) => format!(
            "Ranked #{} with score {}.{:03} over {}% of configured weight.",
            r.position,
            m / 1000,
            m % 1000,
            s.coverage_pct
        ),
        None => format!("Ranked #{} without a score.", r.position),
    }];
    if r.tied_with_previous {
        why.push("Tied with the subject above it; order falls back to subject name.".into());
    }
    if s.low_confidence {
        why.push("Low confidence: coverage or evidence confidence is weak.".into());
    }
    if !s.unknown.is_empty() {
        why.push(format!(
            "Unknown factors, excluded from the score: {:?}.",
            s.unknown
        ));
    }
    why
}

/// Build the report. `is_stale` is the caller's evidence-freshness policy.
pub fn report(
    assessments: &[Assessment],
    config: &PriorityConfig,
    graph: &Graph,
    is_stale: &dyn Fn(&str) -> bool,
) -> Report {
    let ranking = rank(assessments, config, is_stale);
    let by_subject = |id: &str| assessments.iter().find(|a| a.subject() == id);
    let checked: Vec<(&Ranked, Feasibility)> = ranking
        .iter()
        .map(|r| {
            let id = r.score.subject.as_str();
            (r, feasibility(graph, &resume(id), by_subject(id)))
        })
        .collect();
    let pick = checked
        .iter()
        .find(|(r, f)| r.score.score_milli.is_some() && *f == Feasibility::NoKnownBlocker);
    let next_action = pick.and_then(|(r, _)| {
        let a = by_subject(&r.score.subject)?;
        Some(NextAction {
            subject: r.score.subject.clone(),
            action: Action::Resume,
            why_now: why_now(r),
            evidence_ids: evidence(a),
            estimated_factors: r
                .score
                .contributions
                .iter()
                .filter(|c| c.label != Label::Measured)
                .map(|c| c.factor)
                .collect(),
            score: (*r).clone(),
        })
    });
    let reason = next_action.is_none().then(|| {
        "No scored subject is free of known blockers (cycle, unresolved prerequisite or unknown effort).".to_owned()
    });
    let alternatives = checked
        .iter()
        .filter(|(r, _)| Some(&r.score.subject) != next_action.as_ref().map(|n| &n.subject))
        .take(ALTERNATIVES)
        .map(|(r, f)| Alternative {
            subject: r.score.subject.clone(),
            position: r.position,
            feasibility: f.clone(),
        })
        .collect();
    Report {
        schema_version: SCHEMA_VERSION,
        factor_coverage: Factor::ALL
            .iter()
            .map(|f| FactorCoverage {
                factor: *f,
                weight: config.weight(*f),
                coverage: coverage(assessments, *f),
            })
            .collect(),
        knobs: Knobs {
            weights: Factor::ALL
                .iter()
                .map(|f| (*f, config.weight(*f)))
                .collect(),
            effort_ceiling_days: config.effort_ceiling_days(),
            dependency_ceiling: config.dependency_ceiling(),
        },
        ranking,
        next_action,
        reason,
        alternatives,
    }
}
