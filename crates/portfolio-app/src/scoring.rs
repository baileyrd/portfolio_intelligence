//! Deterministic, explainable prioritization scores (#1043 / M6.2).
//!
//! Pure integer arithmetic over validated [`Assessment`]s. A score is advisory: nothing here reads or
//! writes Mill Board priorities (D1, D9). Unknown factors are never zero: they leave the weighted
//! average and are listed, and `coverage_pct` says how much of the configured weight was actually
//! known. Measured, owner-estimated and inferred values stay labelled on every contribution.
use portfolio_domain::prioritization::{
    Assessment, Estimate, Factor, PriorityConfig, Provenance, SCALE,
};
use serde::Serialize;

/// Scores are reported in thousandths of a point (0..=100_000) to keep integer division exact.
pub const MILLI: u64 = 1000;
/// Coverage or evidence confidence below this percentage marks a score low-confidence.
pub const LOW_CONFIDENCE_BELOW: u32 = 50;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    Measured,
    OwnerEstimate,
    Inferred,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Contribution {
    pub factor: Factor,
    pub label: Label,
    pub raw: u32,
    /// 0..=100, higher is higher priority (cost factors inverted).
    pub normalized: u32,
    pub weight: u32,
    /// `weight * normalized`: the numerator share of the score.
    pub weighted: u64,
    /// Some cited evidence is stale under the caller's policy.
    pub stale: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Score {
    pub subject: String,
    /// `sum(weighted) * 1000 / known_weight`; `None` when no weighted factor is known.
    pub score_milli: Option<u64>,
    pub known_weight: u32,
    pub total_weight: u32,
    /// Share of configured weight that is known, 0..=100.
    pub coverage_pct: u32,
    pub contributions: Vec<Contribution>,
    /// Weighted factors with no value. Never counted as zero.
    pub unknown: Vec<Factor>,
    /// Coverage or evidence confidence is below [`LOW_CONFIDENCE_BELOW`], or no score exists.
    pub low_confidence: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Ranked {
    /// 1-based position; ties keep subject order and set `tied_with_previous`.
    pub position: usize,
    pub tied_with_previous: bool,
    pub score: Score,
}

fn label(p: &Provenance) -> (Label, &[String]) {
    match p {
        Provenance::Measured { evidence_ids } => (Label::Measured, evidence_ids),
        Provenance::OwnerEstimate { .. } => (Label::OwnerEstimate, &[]),
        Provenance::Inferred { evidence_ids, .. } => (Label::Inferred, evidence_ids),
    }
}

/// Score one assessment. `is_stale` receives each cited evidence id. Zero-weight factors are
/// ignored entirely: they neither contribute nor count as unknown.
pub fn score(
    assessment: &Assessment,
    config: &PriorityConfig,
    is_stale: &dyn Fn(&str) -> bool,
) -> Score {
    let mut contributions = Vec::new();
    let mut unknown = Vec::new();
    let (mut total_weight, mut known_weight, mut numerator) = (0u32, 0u32, 0u64);
    for factor in Factor::ALL {
        let weight = config.weight(factor);
        if weight == 0 {
            continue;
        }
        total_weight += weight;
        let Estimate::Known { value, provenance } = assessment.estimate(factor) else {
            unknown.push(factor);
            continue;
        };
        let (label, ids) = label(provenance);
        let normalized = config.normalize(factor, *value);
        let weighted = u64::from(weight) * u64::from(normalized);
        known_weight += weight;
        numerator += weighted;
        contributions.push(Contribution {
            factor,
            label,
            raw: *value,
            normalized,
            weight,
            weighted,
            stale: ids.iter().any(|i| is_stale(i)),
        });
    }
    let coverage_pct = known_weight * SCALE / total_weight;
    let weak_evidence = contributions
        .iter()
        .any(|c| c.factor == Factor::EvidenceConfidence && c.normalized < LOW_CONFIDENCE_BELOW);
    Score {
        subject: assessment.subject().to_owned(),
        score_milli: (known_weight > 0).then(|| numerator * MILLI / u64::from(known_weight)),
        known_weight,
        total_weight,
        coverage_pct,
        low_confidence: known_weight == 0 || coverage_pct < LOW_CONFIDENCE_BELOW || weak_evidence,
        contributions,
        unknown,
    }
}

/// Rank by score, highest first. Unscored subjects come last. Ties break by subject, so the order
/// is stable across input order.
pub fn rank(
    assessments: &[Assessment],
    config: &PriorityConfig,
    is_stale: &dyn Fn(&str) -> bool,
) -> Vec<Ranked> {
    let mut scores: Vec<Score> = assessments
        .iter()
        .map(|a| score(a, config, is_stale))
        .collect();
    scores.sort_by(|a, b| {
        b.score_milli
            .cmp(&a.score_milli)
            .then_with(|| a.subject.cmp(&b.subject))
    });
    let mut out: Vec<Ranked> = Vec::with_capacity(scores.len());
    for (i, score) in scores.into_iter().enumerate() {
        let tied = out
            .last()
            .is_some_and(|p| p.score.score_milli == score.score_milli);
        out.push(Ranked {
            position: i + 1,
            tied_with_previous: tied,
            score,
        });
    }
    out
}
