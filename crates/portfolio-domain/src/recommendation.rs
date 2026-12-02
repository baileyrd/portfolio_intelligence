//! Advisory reuse / extend / consolidate / retain / retire recommendations over a dossier (#1040).
//!
//! Pure and deterministic. A recommendation is text for the owner to weigh: it carries no command,
//! never changes code, status or canonical assignment, and `Retire` is only ever repeated from an
//! owner decision, never inferred from similarity (D1, D10). Existing owner decisions govern.
use crate::dossier::{Action, Dimension, Dossier, Verdict};
use crate::overlap::{Flag, Kind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Analyzer identity and version of the rules below.
pub const ANALYZER: &str = "recommendation/1";
pub const NOTICE: &str =
    "Advisory only: nothing here changes code, repositories, status or canonical assignments.";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// A recommendation follows from the dossier or from a single owner stance.
    Advisory,
    /// Recorded owner decisions disagree; no recommendation is made.
    ConflictingDecisions,
    /// The dossier cannot support a recommendation; the rationale says what is missing.
    InsufficientEvidence,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    /// Only a recorded owner decision earns this.
    OwnerDecided,
}

/// A repository worth considering as the surviving side. Reasoning only, never an assignment.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CanonicalCandidate {
    pub repository_id: String,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Recommendation {
    pub status: Status,
    pub action: Option<Action>,
    pub confidence: Confidence,
    pub rationale: String,
    pub tradeoffs: Vec<String>,
    pub remaining_validation: Vec<String>,
    /// Documented contracts that would lose their only home if the pair were merged.
    pub potential_loss: Vec<String>,
    pub canonical_candidate: Option<CanonicalCandidate>,
    /// Ids of the recorded owner decisions considered.
    pub decisions: Vec<String>,
    pub analyzer: String,
    pub notice: String,
}

pub fn recommend(d: &Dossier) -> Recommendation {
    let stances: BTreeSet<Action> = d.decisions.iter().map(|x| x.stance).collect();
    let ids: Vec<String> = d.decisions.iter().map(|x| x.id.clone()).collect();
    let mut r = Recommendation {
        status: Status::Advisory,
        action: None,
        confidence: Confidence::Low,
        rationale: String::new(),
        tradeoffs: vec![],
        remaining_validation: validation(d),
        potential_loss: d.only_a.iter().chain(&d.only_b).cloned().collect(),
        canonical_candidate: None,
        decisions: ids,
        analyzer: ANALYZER.to_string(),
        notice: NOTICE.to_string(),
    };
    if stances.len() > 1 {
        r.status = Status::ConflictingDecisions;
        r.rationale = format!(
            "Recorded owner decisions disagree ({}); the owner must reconcile them first.",
            join(&stances)
        );
        return r;
    }
    if let Some(&stance) = stances.iter().next() {
        r.action = Some(stance);
        r.confidence = Confidence::OwnerDecided;
        r.rationale = format!(
            "The owner already decided {}; that governs. A decision records no target side, so agreement on direction is not established and no canonical side is inferred: read the cited decisions.",
            join(&stances)
        );
        r.tradeoffs = tradeoffs(stance, &r.potential_loss);
        return r;
    }
    if let Some(why) = insufficient(d) {
        r.status = Status::InsufficientEvidence;
        r.rationale = why;
        return r;
    }
    let (action, why) = match d.overlap.kind {
        Kind::SameNameDifferentFunction => (
            Action::Retain,
            "Same name but different documented operations: distinct functions.".to_string(),
        ),
        Kind::Complementary => (
            Action::Retain,
            "One repository consumes a package the other publishes: parts of one system, not duplicates."
                .to_string(),
        ),
        _ => supported(d),
    };
    r.action = Some(action);
    r.rationale = why;
    r.canonical_candidate = canonical(d, action);
    r.tradeoffs = tradeoffs(action, &r.potential_loss);
    // No behavior, test or security evidence is read, so nothing inferred earns more than Medium, and
    // Medium needs a compared interface (a dependency is only context, so none is read yet) and no possible
    // functionality loss (retaining both sides loses nothing).
    let facts_known = verdict(d, Dimension::Interfaces) != Verdict::Unknown;
    r.confidence = if facts_known && (r.potential_loss.is_empty() || action == Action::Retain) {
        Confidence::Medium
    } else {
        Confidence::Low
    };
    r
}

/// Agreeing documented operations: reuse the side that already covers the other, else consolidate.
fn supported(d: &Dossier) -> (Action, String) {
    match (d.only_a.is_empty(), d.only_b.is_empty()) {
        (true, true) => (
            Action::Consolidate,
            "Both sides document the same operations and neither documents anything the other lacks.".into(),
        ),
        (false, true) | (true, false) => (
            Action::Reuse,
            "One side documents everything the other does and more; the smaller side may reuse it.".into(),
        ),
        (false, false) => (
            Action::Consolidate,
            "The documented operations agree, but each side also documents capabilities the other lacks.".into(),
        ),
    }
}

fn insufficient(d: &Dossier) -> Option<String> {
    if verdict(d, Dimension::Operations) == Verdict::Unknown {
        return Some("Operations could not be compared (a side has no description).".into());
    }
    if d.overlap.kind == Kind::PlannedOverlap {
        return Some(
            "A side is only planned; there is nothing shipped to reuse or consolidate yet.".into(),
        );
    }
    let flagged = |f: Flag| d.overlap.a.flags.contains(&f) || d.overlap.b.flags.contains(&f);
    if flagged(Flag::Stale) || flagged(Flag::Conflicting) {
        return Some(
            "Evidence is stale or conflicting on a side; refresh it before deciding.".into(),
        );
    }
    None
}

fn canonical(d: &Dossier, action: Action) -> Option<CanonicalCandidate> {
    if !matches!(action, Action::Reuse | Action::Extend | Action::Consolidate) {
        return None;
    }
    // The side documenting more than the other is the one the other would reuse.
    let (repo, extra) = match (d.only_a.len(), d.only_b.len()) {
        (a, b) if a > b => (&d.overlap.a.repository_id, a),
        (a, b) if b > a => (&d.overlap.b.repository_id, b),
        _ => (&d.overlap.a.repository_id, 0),
    };
    let reason = if extra == 0 {
        format!("Neither side documents more; {repo} is only first in order, not preferred.")
    } else {
        format!("{repo} documents {extra} capability(ies) the other lacks.")
    };
    Some(CanonicalCandidate {
        repository_id: repo.clone(),
        reason,
    })
}

fn tradeoffs(action: Action, loss: &[String]) -> Vec<String> {
    let mut t = match action {
        Action::Consolidate => {
            vec!["Less duplicate upkeep, but a migration and a single point of change.".to_string()]
        }
        Action::Reuse | Action::Extend => {
            vec!["Less new code, but a new dependency between the two repositories.".to_string()]
        }
        Action::Retain => {
            vec!["Keeps both independent, at the cost of two things to maintain.".to_string()]
        }
        Action::Retire => {
            vec!["Removes upkeep, but anything only the retired side does is lost.".to_string()]
        }
    };
    if !loss.is_empty() && !matches!(action, Action::Retain) {
        t.push(format!("Possible functionality loss: {}.", loss.join(", ")));
    }
    t
}

fn validation(d: &Dossier) -> Vec<String> {
    d.findings
        .iter()
        .filter(|f| f.verdict == Verdict::Unknown)
        .map(|f| format!("{:?}: {}", f.dimension, f.summary))
        .collect()
}

fn verdict(d: &Dossier, dim: Dimension) -> Verdict {
    d.findings
        .iter()
        .find(|f| f.dimension == dim)
        .map_or(Verdict::Unknown, |f| f.verdict)
}

fn join(s: &BTreeSet<Action>) -> String {
    s.iter()
        .map(|a| format!("{a:?}").to_lowercase())
        .collect::<Vec<_>>()
        .join(" vs ")
}

/// Plain-text report, stable for a given input.
pub fn report(r: &Recommendation) -> String {
    let mut o = String::new();
    let action = r
        .action
        .map_or("none".to_string(), |a| format!("{a:?}").to_lowercase());
    o.push_str(&format!(
        "status: {:?}\naction: {action}\nconfidence: {:?}\n",
        r.status, r.confidence
    ));
    o.push_str(&format!("rationale: {}\n", r.rationale));
    for (k, v) in [
        ("tradeoff", &r.tradeoffs),
        ("validate", &r.remaining_validation),
        ("may lose", &r.potential_loss),
    ] {
        for x in v {
            o.push_str(&format!("{k}: {x}\n"));
        }
    }
    if let Some(c) = &r.canonical_candidate {
        o.push_str(&format!(
            "canonical candidate: {} ({})\n",
            c.repository_id, c.reason
        ));
    }
    o.push_str(&format!("{}\n", r.notice));
    o
}
