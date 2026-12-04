//! Structured comparison dossier over one overlap candidate (#1039).
//!
//! Pure and deterministic. Every dimension is always present, in fixed order, and is one of
//! agreement, difference, recorded or unknown; an absent comparison is never an agreement.
//! Nothing here executes source, invents a benchmark or recommends an action (#1040 does that).
use crate::content::Candidate;
use crate::overlap::{compare, Kind, Overlap, RepoFacts, Side};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Analyzer identity and version of the dossier rules below.
pub const ANALYZER: &str = "dossier/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    Operations,
    Interfaces,
    Behavior,
    Constraints,
    Security,
    Performance,
    Decisions,
}

const ALL: [Dimension; 7] = [
    Dimension::Operations,
    Dimension::Interfaces,
    Dimension::Behavior,
    Dimension::Constraints,
    Dimension::Security,
    Dimension::Performance,
    Dimension::Decisions,
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Agreement,
    Difference,
    /// A recorded owner decision applies; the dossier reports it and weighs nothing.
    Recorded,
    /// Not compared or not comparable. The summary says what is missing.
    Unknown,
}

/// Revision-bound pointer to evidence a finding rests on.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Cite {
    pub repository_id: String,
    pub commit: String,
    pub path: String,
    pub line: u32,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Finding {
    pub dimension: Dimension,
    pub verdict: Verdict,
    pub summary: String,
    pub cites: Vec<Cite>,
}

/// What an owner decided to do about a pair or its repositories. Only the owner records one.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Reuse,
    Extend,
    Consolidate,
    Retain,
    Retire,
}

/// A decision the owner already recorded about one or more repositories (D1: it governs).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerDecision {
    pub id: String,
    pub repositories: BTreeSet<String>,
    pub text: String,
    pub stance: Action,
    /// Where the decision is recorded (locator or URL), so it can be checked.
    pub source: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Dossier {
    pub overlap: Overlap,
    /// One finding per [`Dimension`], in declaration order.
    pub findings: Vec<Finding>,
    /// Documented contracts of the first side's repository with no counterpart in the second's.
    /// Only a shipped, agreeing, unflagged (not stale, planned or conflicting) match counts as a
    /// counterpart: anything weaker stays listed, so coverage is never inferred from it.
    pub only_a: Vec<String>,
    pub only_b: Vec<String>,
    pub decisions: Vec<OwnerDecision>,
    pub analyzer: String,
}

/// Build the dossier for `overlap`. `a_caps`/`b_caps` are all visible capabilities of the two
/// repositories (access already applied, D43); `decisions` likewise.
pub fn build(
    overlap: &Overlap,
    a_caps: &[Candidate],
    b_caps: &[Candidate],
    facts: &[RepoFacts],
    decisions: &[OwnerDecision],
    is_stale: &dyn Fn(&Candidate) -> bool,
) -> Dossier {
    let (ra, rb) = (&overlap.a.repository_id, &overlap.b.repository_id);
    // Facts count only at the exact revision of each side's capability evidence.
    let at = |s: &Side| -> Vec<&RepoFacts> {
        facts
            .iter()
            .filter(|f| f.repository_id == s.repository_id && f.commit == s.evidence.commit)
            .collect()
    };
    let (fa, fb) = (at(&overlap.a), at(&overlap.b));
    let both: Vec<Candidate> = a_caps.iter().chain(b_caps).cloned().collect();
    let all = compare(&both, facts, is_stale, usize::MAX);
    let matched = |repo: &String, contract: &String| {
        all.items.iter().any(|o| {
            let sides = [&o.a, &o.b];
            sides
                .iter()
                .any(|s| &s.repository_id == repo && &s.contract == contract)
                && o.kind == Kind::SupportedOverlap
                && sides.iter().all(|s| s.flags.is_empty())
        })
    };
    let only = |caps: &[Candidate]| -> Vec<String> {
        let mut v: Vec<String> = caps
            .iter()
            .filter(|c| !matched(&c.repository_id, &c.contract))
            .map(|c| c.contract.clone())
            .collect();
        v.sort();
        v.dedup();
        v
    };
    let decisions: Vec<OwnerDecision> = {
        let mut d: Vec<_> = decisions
            .iter()
            .filter(|d| {
                // Names the pair, and only the pair: a decision about `ra` and some third repository is not about this pair.
                let named = |r: &String| d.repositories.contains(r);
                (named(ra) || named(rb)) && d.repositories.iter().all(|r| r == ra || r == rb)
            })
            .cloned()
            .collect();
        d.sort_by(|p, q| p.id.cmp(&q.id));
        d
    };
    let findings = ALL
        .iter()
        .map(|&d| finding(d, overlap, &fa, &fb, &decisions))
        .collect();
    Dossier {
        overlap: overlap.clone(),
        findings,
        only_a: only(a_caps),
        only_b: only(b_caps),
        decisions,
        analyzer: ANALYZER.to_string(),
    }
}

fn cite(s: &Side) -> Cite {
    Cite {
        repository_id: s.repository_id.clone(),
        commit: s.evidence.commit.clone(),
        path: s.evidence.path.clone(),
        line: s.evidence.line,
        sha256: s.evidence.sha256.clone(),
    }
}

fn unknown(dimension: Dimension, why: &str) -> Finding {
    Finding {
        dimension,
        verdict: Verdict::Unknown,
        summary: why.to_string(),
        cites: vec![],
    }
}

fn finding(
    d: Dimension,
    o: &Overlap,
    fa: &[&RepoFacts],
    fb: &[&RepoFacts],
    decisions: &[OwnerDecision],
) -> Finding {
    let both = vec![cite(&o.a), cite(&o.b)];
    match d {
        Dimension::Operations => {
            let (verdict, summary) = match o.kind {
                Kind::SupportedOverlap => (
                    Verdict::Agreement,
                    format!("Both repositories document the operation in agreeing text ({}% in common).", o.similarity_pct),
                ),
                Kind::PlannedOverlap => (
                    Verdict::Agreement,
                    "Documented text agrees, but a side is only planned: agreement on intent, not on shipped behavior.".into(),
                ),
                Kind::SameNameDifferentFunction => (
                    Verdict::Difference,
                    format!("Same name but different documented operation ({}% in common).", o.similarity_pct),
                ),
                Kind::Complementary => (
                    Verdict::Difference,
                    "Related wording but different documented operations.".into(),
                ),
                Kind::UnverifiedNameMatch => {
                    return unknown(d, "Same name but a side has no description; operations cannot be compared.")
                }
            };
            Finding {
                dimension: d,
                verdict,
                summary,
                cites: both,
            }
        }
        Dimension::Interfaces => {
            if fa.is_empty() || fb.is_empty() {
                return unknown(
                    d,
                    "Dependency and structure facts are missing at the evidence revision for a side; interfaces not compared.",
                );
            }
            let s = &o.support;
            // No interface is read, so there is nothing to compare: a declared dependency or shared
            // structure is context, never a verdict, until comparable interface evidence exists.
            let link = match &s.link {
                Some(l) => format!(
                    "Declared dependency (context, not a verdict; supplied repository facts, uncited): {} depends on package {} published by {}. ",
                    l.consumer, l.package, l.provider
                ),
                None => String::new(),
            };
            unknown(
                d,
                &format!(
                    "No comparable interface evidence. {link}Structure only (not a verdict): shared dependencies: {}; shared paths: {}.",
                    list(&s.shared_dependencies),
                    list(&s.shared_paths)
                ),
            )
        }
        Dimension::Behavior => {
            let tests = |f: &[&RepoFacts]| {
                f.iter().any(|f| {
                    f.paths
                        .iter()
                        .any(|p| p.to_ascii_lowercase().contains("test"))
                })
            };
            unknown(
                d,
                &format!(
                    "Behavior not compared: no code run or read. Test paths present: {} / {}.",
                    yes(tests(fa)),
                    yes(tests(fb))
                ),
            )
        }
        Dimension::Constraints => unknown(
            d,
            "No constraint evidence (limits, licences, platforms) was read for either side.",
        ),
        Dimension::Security => unknown(d, "No security evidence was read for either side."),
        Dimension::Performance => unknown(
            d,
            "Not comparable: no measurement was taken and none is inferred from documentation.",
        ),
        Dimension::Decisions => {
            if decisions.is_empty() {
                return unknown(d, "No recorded owner decision names either repository.");
            }
            let ids: Vec<&str> = decisions.iter().map(|d| d.id.as_str()).collect();
            Finding {
                dimension: d,
                verdict: Verdict::Recorded,
                summary: format!("Recorded owner decisions apply: {}.", ids.join(", ")),
                cites: vec![],
            }
        }
    }
}

fn list(v: &[String]) -> String {
    if v.is_empty() {
        "none".into()
    } else {
        v.join(", ")
    }
}

fn yes(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}
